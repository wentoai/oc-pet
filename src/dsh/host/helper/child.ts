// @ts-nocheck
/**
 * 桌宠子进程本体：拉起、bridge 管道通信、停止与等待退出。
 *
 * 不决定何时重启（归 ./restart），不解析可执行文件路径（归 ../../plugin/desktop/spawn）。
 * 必须始终成立：新旧进程绝不重叠，stop 之后不得再写管道。
 * @module oc-pet/src/host/helper/child
 */
import { mkdirSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { ocPetDataRoot } from '../dsh-home.ts';
import { HELPER_QUIT_REQUEST_MS, HELPER_QUIT_WAIT_MS, requestHelperQuit } from './quit.ts';
import { BRIDGE_PREFIX } from './bridge.ts';
import type { BridgeHandler, BridgeRequest, BridgeResponse } from './bridge.ts';
import {
  HELPER_STABLE_MS,
  HELPER_STOP_TIMEOUT_MS,
  waitChildExitWithin,
  waitForChildExit,
  RESTART_BASE_MS_DEFAULT,
  RESTART_MAX_FAILURES_DEFAULT,
  crashLoopAdvice,
  describeExit,
  envPositiveInt,
  helperRunIsStable,
  restartBackoffDelayMs,
  shouldCircuitBreak,
} from './restart.ts';

/** 构造 HelperProcess 的选项；command 必填（指向 rune-pet 可执行文件）。 */
export interface HelperOptions {
  command: string;
  args?: string[];
  cwd?: string;
  env?: Record<string, string | undefined>;
  /** bridge 协议处理器：桌宠的每条请求（配置/余额/碎碎念/素材等）都经它应答 */
  bridgeHandler?: BridgeHandler;
}

/** 最小日志接口（宿主传 console 或统一日志器）；与 log-file 的 LoggerLike 同形。 */
type Logger = {
  info?: (message: string) => void;
  warn?: (message: string) => void;
  error?: (message: string) => void;
  debug?: (message: string) => void;
};

/**
 * spawn 桌宠用的环境变量（纯函数，可独立测试）。
 *
 * DSH_PET_HOST_PID：把宿主自己的 pid 交给桌宠，供其判断「宿主还在不在」。
 * 环境变量统一在这里构造，避免各启动点漏传。
 */
export function helperSpawnEnv(hostPid: number, extra?: Record<string, string | undefined>): NodeJS.ProcessEnv {
  return { ...process.env, DSH_PET_HOST_PID: String(hostPid), ...extra };
}

/** 一个桌宠子进程的生命周期：启动、协议读写、停止、崩溃重启。 */
export class HelperProcess {
  declare readonly options: HelperOptions;
  declare readonly logger: Logger;
  declare private child?: import('node:child_process').ChildProcess;
  declare private stopping: boolean;
  declare private restartTimer?: NodeJS.Timeout;
  /** 连续崩溃计数（稳定运行 ≥3 分钟清零；达上限触发熔断） */
  declare private restartFailures: number;
  /** 最近一次 start() 的时间戳（稳定性判定基准） */
  declare private lastStartAt: number;
  /** stdout 按行缓冲（协议行按 \n 切分）。用 declare + 构造器赋值，避免类字段降级出外部 helper */
  declare private stdoutBuffer: string;
  /** stderr 按行缓冲：bridge 回调地址只出现一次，data 事件不保证按行切分 */
  declare private stderrBuffer: string;
  /** 最近一次拉起的命令身份：崩溃与熔断日志都要带它 */
  declare private launchIdentity: string;
  /** helper 的 bridge 回调地址（`http://127.0.0.1:<port>/respond`）：/quit 就发到这个端口的兄弟路径 */
  declare private callbackUrl: string;
  /** 本次拉起的退出令牌：helper 只接受带这个头的 /quit，防止本机别的进程随手关掉桌宠 */
  declare private callbackToken: string;

  constructor(options: HelperOptions, logger: Logger = console) {
    this.options = options;
    this.logger = logger;
    this.child = undefined;
    this.stopping = false;
    this.restartTimer = undefined;
    this.restartFailures = 0;
    this.lastStartAt = 0;
    this.stdoutBuffer = '';
    this.stderrBuffer = '';
    this.launchIdentity = '';
    this.callbackUrl = '';
    this.callbackToken = '';
  }

  /** 拉起子进程；已有子进程在跑或正在停止时直接返回现有句柄。 */
  start(): import('node:child_process').ChildProcess | undefined {
    if (this.child || this.stopping) return this.child;
    this.lastStartAt = Date.now();
    const command = this.options.command;
    const args = this.options.args || [];
    this.launchIdentity = ` · runtime=${command}`;
    // 每次拉起换一把退出令牌，并把上一轮的旧回调地址丢掉：端口是随机分配的，旧地址指向已死的进程
    const callbackToken = randomBytes(16).toString('hex');
    this.callbackToken = callbackToken;
    this.callbackUrl = '';

    // cwd 必须落在包目录之外：Windows 不允许重命名或删除活进程的当前目录，否则更新 npm 包时
    // 无法整体覆盖。资源解析与 CWD 无关，故用数据目录。
    const cwd = this.options.cwd || ocPetDataRoot();
    mkdirSync(cwd, { recursive: true });
    const child = spawn(command, args, {
      cwd,
      // DSH_PET_CALLBACK_TOKEN：helper 用它校验 /quit 请求头，只有宿主能请它优雅退出（销毁托盘）。
      env: helperSpawnEnv(process.pid, { ...this.options.env, DSH_PET_CALLBACK_TOKEN: callbackToken }),
      stdio: ['pipe', 'pipe', 'pipe'], // stdin 也要：bridge 协议响应回写（兼容不提供 cb 的旧协议）
      windowsHide: true,
    });
    this.child = child;
    // 「启动成功」在 spawn 返回后立刻可写，但那时进程可能正在崩：等满稳定阈值仍活着再补一行。
    const stableTimer = setTimeout(() => {
      if (this.child === child && !this.stopping) {
        this.logger.info?.(`oc-pet desktop pet stable for ${HELPER_STABLE_MS / 60_000}m${this.launchIdentity}`);
      }
    }, HELPER_STABLE_MS);
    stableTimer.unref?.();
    child.once('error', (error) => {
      this.logger.error?.(`oc-pet desktop pet failed to start: ${error.message}${this.launchIdentity}`);
      // spawn 失败（ENOENT / EACCES）只发 error 不发 exit：不能留一个没跑起来的子进程挡住之后每次
      // start；而活着的进程报错（例如 kill 失败）必须继续等它的 exit。
      if (child.pid === undefined && this.child === child) {
        this.child = undefined;
        clearTimeout(stableTimer);
        this.scheduleRestart();
      }
    });
    child.once('exit', (code, signal) => {
      if (this.child !== child) return;
      this.child = undefined;
      clearTimeout(stableTimer);
      if (!this.stopping) {
        // 已有另一个桌宠实例（跨 OpenCode server 单实例锁）→ 低频重试，等对方退出后接管
        if (code === 42) {
          this.logger.debug?.('[oc-pet desktop pet] 已有另一个桌宠实例在运行，60s 后重试');
          if (this.restartTimer) clearTimeout(this.restartTimer);
          this.restartTimer = setTimeout(() => {
            this.restartTimer = undefined;
            if (!this.stopping) this.start();
          }, 60_000);
          this.restartTimer.unref?.();
          return;
        }
        this.logger.warn?.(
          `oc-pet desktop pet exited (${describeExit(code, signal)})${this.launchIdentity}; restarting`,
        );
        this.scheduleRestart();
      }
    });
    child.stdout.on('data', (chunk) => {
      this.onStdoutChunk(String(chunk));
    });
    child.stderr.on('data', (chunk) => {
      this.stderrBuffer += String(chunk);
      let nl: number;
      while ((nl = this.stderrBuffer.indexOf('\n')) >= 0) {
        const line = this.stderrBuffer.slice(0, nl).trim();
        this.stderrBuffer = this.stderrBuffer.slice(nl + 1);
        if (!line) continue;
        // 回调地址只在 stderr 上、且只在 ready 之后出现一次：抓到它才有资格请 helper 优雅退出
        const callback = /bridge callback: (http:\/\/127\.0\.0\.1:\d+)\/respond/.exec(line);
        if (callback) this.callbackUrl = `${callback[1]}/respond`;
        this.logger.warn?.(`[oc-pet desktop pet] ${line}`);
      }
    });
    child.stdin?.on('error', () => {
      /* EPIPE 等：进程退出/重启期间回写失败静默（下一轮 start 重建管道） */
    });
    return child;
  }

  /** stdout 按行缓冲：`dsh-pet-bridge:` 前缀整行 = 协议请求，其余 = 日志行。 */
  private onStdoutChunk(chunk: string): void {
    this.stdoutBuffer += chunk;
    let nl: number;
    while ((nl = this.stdoutBuffer.indexOf('\n')) >= 0) {
      const line = this.stdoutBuffer.slice(0, nl);
      this.stdoutBuffer = this.stdoutBuffer.slice(nl + 1);
      const trimmed = line.trim();
      if (!trimmed) continue;
      if (trimmed.startsWith(BRIDGE_PREFIX)) {
        void this.handleBridgeLine(trimmed);
        continue;
      }
      this.logger.debug?.(`[oc-pet desktop pet] ${trimmed}`);
    }
  }

  /** 处理一条协议请求：交给宿主 bridgeHandler，结果 POST 回桌宠的本地回调服务器
   *  （cb 由请求行携带；不走 stdin 兼容不提供回调地址的旧协议） */
  private async handleBridgeLine(line: string): Promise<void> {
    const child = this.child;
    if (!child?.stdin || !this.options.bridgeHandler) return;
    let req: BridgeRequest;
    try {
      req = JSON.parse(line.slice(BRIDGE_PREFIX.length)) as BridgeRequest;
    } catch {
      this.logger.warn?.('[oc-pet desktop pet] bridge 协议行非法，已忽略');
      return;
    }
    if (typeof req.id !== 'number') return;
    // 备用来源：stderr 那行可能被日志级别吞掉或来得晚，请求行里的 cb 是同一个地址
    if (typeof req.cb === 'string' && /^https?:[/][/]/.test(req.cb)) this.callbackUrl = req.cb;
    try {
      // bridgeHandler 返回完整 BridgeResponse（含 id）；异常时兜底 500
      const resp = await this.options.bridgeHandler(req);
      this.sendBridgeResponse(req, resp);
    } catch (e) {
      this.sendBridgeResponse(req, {
        id: req.id,
        status: 500,
        contentType: 'application/json; charset=utf-8',
        body: JSON.stringify({ error: `bridge handler error: ${e instanceof Error ? e.message : String(e)}` }),
      });
    }
  }

  /** 把应答发回桌宠：优先 POST 到请求行携带的 cb（本地回调服务器）；无 cb 时回写 stdin。 */
  private sendBridgeResponse(req: BridgeRequest, resp: BridgeResponse): void {
    const cb = typeof req.cb === 'string' && /^https?:[/][/]/.test(req.cb) ? req.cb : '';
    if (cb) {
      void fetch(cb, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(resp),
      }).catch(() => {
        /* 回调失败（桌宠已退出等）：请求端会超时降级，这里静默 */
      });
      return;
    }
    const child = this.child;
    if (!child?.stdin || child.stdin.destroyed) return;
    try {
      child.stdin.write(BRIDGE_PREFIX + JSON.stringify(resp) + '\n');
    } catch {
      /* ignore */
    }
  }

  /** 置停止位并清重启定时器：之后子进程 exit 不得再被当成崩溃重启。 */
  private beginStop(reason: string): void {
    this.stopping = true;
    if (this.restartTimer) clearTimeout(this.restartTimer);
    this.restartTimer = undefined;
    this.logger.debug?.(`oc-pet desktop pet stopping (${reason})`);
  }

  /** 停止 helper：发 SIGTERM 即返回，不等它退出。宿主退出 / 插件卸载路径用它——宿主马上就没了
   *  （Windows 有 job 对象、POSIX 有 helper 自己的 host-liveness 兜底）。
   *  停止后要立刻重启的场景必须用 stopAndWait()，否则新旧进程会短暂重叠。 */
  stop(reason = 'plugin-disposed'): void {
    this.beginStop(reason);
    const child = this.child;
    if (!child) return;
    child.kill();
  }

  /**
   * 停止 helper 并等它真正退出：只发一次 SIGTERM 就 spawn 新进程是不行的——桌宠收到 SIGTERM 后
   * 销毁托盘/窗口是异步的（几百 ms 起），旧窗口还没消失、新窗口已经画出来，桌面上会短暂出现
   * 「两只宠物」。所以：① 先置 `stopping`（由 beginStop() 完成），守护逻辑不得把这次主动停止
   * 误判成崩溃去自动重启；② 先请它自己退（POST /quit）：Windows 上 kill() 是 TerminateProcess，
   * 信号到不了窗口线程，托盘图标没人删——重启几次通知区就多几个「幽灵图标」；③ 只等 `exit`
   * 不等 `close`——stdio 管道关闭远早于进程真正退出；④ `timeoutMs` 是整段停止的总预算：请退
   * 请求、等它自己退、等 kill 生效都从同一 deadline 扣；预算耗尽后升级 SIGKILL 再给 1s 宽限，
   * 配置保存绝不能被无限挂住。
   */
  async stopAndWait(reason = 'plugin-disposed', timeoutMs = HELPER_STOP_TIMEOUT_MS): Promise<void> {
    this.beginStop(reason);
    const child = this.child;
    if (!child) return;
    const deadline = Date.now() + timeoutMs;
    const remaining = (): number => Math.max(0, deadline - Date.now());
    const canRequestQuit = Boolean(this.callbackUrl && this.callbackToken);
    const accepted = canRequestQuit
      ? await requestHelperQuit({
          callbackUrl: this.callbackUrl,
          token: this.callbackToken,
          timeoutMs: Math.max(1, Math.min(HELPER_QUIT_REQUEST_MS, remaining())),
        })
      : false;
    if (!canRequestQuit) {
      this.logger.debug?.(`oc-pet desktop pet 无回调地址/令牌，直接硬杀（${reason}）`);
    } else if (!accepted) {
      this.logger.warn?.(`oc-pet desktop pet 请退失败，退回硬杀（${reason}）`);
    }
    if (accepted) {
      await waitChildExitWithin(child, Math.min(HELPER_QUIT_WAIT_MS, remaining()));
      if (this.child !== child) return;
    }
    try {
      child.kill();
    } catch {
      /* 已经退出了 */
    }
    const killBudget = remaining();
    await waitForChildExit(child, killBudget, () => {
      this.logger.warn?.(`oc-pet desktop pet 未在 ${killBudget}ms 内退出，升级 SIGKILL（${reason}）`);
      try {
        child.kill('SIGKILL');
      } catch {
        /* 已经退出了 */
      }
    });
  }

  private scheduleRestart(): void {
    if (this.restartTimer || this.stopping) return;
    // 指数退避（750ms 起 2x，封顶 30s）+ 熔断（连续崩溃 12 次约 3 分钟后停止重启）；两个阈值都可配
    // （DSH_PET_RESTART_BASE_MS / DSH_PET_RESTART_MAX_FAILURES），稳定运行 ≥3 分钟清零。
    if (helperRunIsStable(Date.now() - this.lastStartAt)) {
      this.restartFailures = 0;
    } else {
      this.restartFailures += 1;
    }
    if (shouldCircuitBreak(this.restartFailures, this.resolveMaxFailures())) {
      this.logger.error?.(
        `oc-pet desktop pet crashed ${this.restartFailures} consecutive times; circuit breaker tripped, ` +
          `no more restarts${this.launchIdentity} · 建议：${crashLoopAdvice(process.platform)}`,
      );
      return;
    }
    const base = this.resolveRestartBaseMs();
    const delay = restartBackoffDelayMs(this.restartFailures - 1, base);
    this.logger.warn?.(
      `oc-pet desktop pet exited; restarting in ${Math.round(delay)}ms ` +
        `(attempt ${this.restartFailures}, consecutive-crash limit ${this.resolveMaxFailures()})`,
    );
    this.restartTimer = setTimeout(() => {
      this.restartTimer = undefined;
      this.start();
    }, delay);
    this.restartTimer.unref?.();
  }

  /** 退避基值：DSH_PET_RESTART_BASE_MS（ms，>0）可调，默认 750。 */
  private resolveRestartBaseMs(): number {
    return envPositiveInt(process.env.DSH_PET_RESTART_BASE_MS, RESTART_BASE_MS_DEFAULT);
  }

  /** 熔断阈值：DSH_PET_RESTART_MAX_FAILURES（次，>0）可调，默认 12。 */
  private resolveMaxFailures(): number {
    return envPositiveInt(process.env.DSH_PET_RESTART_MAX_FAILURES, RESTART_MAX_FAILURES_DEFAULT);
  }
}
