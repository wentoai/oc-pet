// @ts-nocheck
/**
 * Rune 桌宠进程的拉起与停止：定位可执行文件、注入环境与 bridge 回调。
 *
 * 不算宠物列表（归 ./pets），不决定何时重启（归 ./sync 的调用方）。
 * 不解析可执行文件路径以外的运行时信息。
 * @module oc-pet/src/host/plugin/desktop/spawn
 */
import { join } from 'node:path';
import { existsSync, statSync } from 'node:fs';
import { PACKAGE_ROOT } from '../../paths.ts';
import type { DesktopHelperDeps } from './types.ts';
import type { DesktopPets } from './pets.ts';
import { toBridgeResponse } from './bridge-response.ts';
import { HelperProcess } from '../../helper-process.ts';

/** DesktopSpawn的输入。 */
export type DesktopSpawnInput = Pick<DesktopHelperDeps, 'getHandlePetRoute' | 'log' | 'thumbUserRoot'> &
  Pick<DesktopPets, 'getHasDesktopPet' | 'getTrayOn'>;

/** 判断路径是否为非空文件（不验证可执行格式）。 */
function isNonEmptyFile(path: string): boolean {
  try {
    const stat = statSync(path);
    return stat.isFile() && stat.size > 0;
  } catch {
    return false;
  }
}

/** 判断当前环境能否跑起图形窗口（Linux 服务器 / 容器无显示环境时跳过）。 */
function hasGraphicalDisplay(): boolean {
  if (process.platform !== 'linux') return true;
  if (process.env.OC_PET_DESKTOP_FORCE === '1') return true;
  return Boolean(process.env.DISPLAY || process.env.WAYLAND_DISPLAY);
}

/**
 * 定位 Rune 桌宠可执行文件。
 *
 * 优先级：OC_PET_RUNE_PATH / DSH_PET_RUNE_PATH → 本地构建产物（GNU / MSVC、release / debug）
 * → 打包目录（rune-pet/bin）。找不到时返回 undefined。
 */
export function resolveRunePath(candidates: Array<string | undefined> = []): string | undefined {
  const exeName = process.platform === 'win32' ? 'rune-pet.exe' : 'rune-pet';
  const seen = new Set();
  const list = [];
  const push = (value) => {
    if (!value || seen.has(value)) return;
    seen.add(value);
    list.push(value);
  };
  for (const value of candidates) push(value);
  push(process.env.OC_PET_RUNE_PATH);
  push(process.env.DSH_PET_RUNE_PATH);
  push(join(PACKAGE_ROOT, 'rune-pet', 'target', 'x86_64-pc-windows-gnu', 'release', exeName));
  push(join(PACKAGE_ROOT, 'rune-pet', 'target', 'x86_64-pc-windows-gnu', 'debug', exeName));
  push(join(PACKAGE_ROOT, 'rune-pet', 'target', 'release', exeName));
  push(join(PACKAGE_ROOT, 'rune-pet', 'target', 'debug', exeName));
  push(join(PACKAGE_ROOT, 'rune-pet', 'rune-pet.exe'));
  push(join(PACKAGE_ROOT, 'rune-pet', 'bin', exeName));
  return list.find(isNonEmptyFile);
}

/**
 * 创建桌宠进程的拉起与停止句柄：进程内宿主跳过，其余 spawn Rune 可执行文件并按配置重启。
 */
export function createDesktopSpawn(deps: DesktopSpawnInput) {
  const { getHandlePetRoute, log, thumbUserRoot, getHasDesktopPet, getTrayOn } = deps;

  let desktopModeEverActive = false;

  let helper: HelperProcess | undefined;

  let disposed = false;

  let displayWarned = false;

  let noDesktopSkipped = false;

  const launchHelper = (runtimePath: string): void => {
    if (helper || disposed) return;
    // 无桌面宠物时：只有「桌面模式曾启用过且托盘还开着」才值得为托盘常驻，否则不启动
    if (!getHasDesktopPet() && !(desktopModeEverActive && getTrayOn())) return;
    const assetsDir = process.env.OC_PET_RUNE_ASSETS || join(PACKAGE_ROOT, 'assets', 'rune-anim');
    if (!existsSync(assetsDir)) {
      log.warn(
        `[oc-pet] 未找到 Rune 动画素材目录：${assetsDir}，可运行 npm run build:rune-anim 从 assets/webm 生成`,
      );
    }
    const helperEnv: Record<string, string | undefined> = {
      // 打开 bridge 协议：Rune 向 stdout 写请求，宿主把应答 POST 到其本地回调端口
      DSH_PET_BRIDGE: '1',
      OC_PET_RUNE_ASSETS: assetsDir,
    };
    const icon = join(PACKAGE_ROOT, 'assets', 'logo.png');
    if (existsSync(icon)) helperEnv.OC_PET_RUNE_ICON = icon;
    helper = new HelperProcess(
      {
        command: runtimePath,
        args: [],
        env: helperEnv,
        // bridge 协议处理器 = HTTP 路由同一份 handlePetRoute（业务逻辑唯一，两端天然一致）；
        // 形状转换在 ./bridge-response，本模块只管把请求转进去。
        bridgeHandler: async (req) => {
          const result = await getHandlePetRoute()(req.url ?? '/', req.method ?? 'GET', req.body);
          return toBridgeResponse(req.id, result);
        },
      },
      log,
    );
    try {
      helper.start();
      desktopModeEverActive = true; // 此后即使桌面宠物清零也保留进程：托盘常驻，可随时切回来
      log.info(`[oc-pet] Rune 桌面宠物已启动：${runtimePath}`);
    } catch (e) {
      log.warn(`[oc-pet] Rune 桌面宠物启动失败：${e instanceof Error ? e.message : String(e)}`);
      helper = undefined;
    }
  };

  const startHelper = (): void => {
    if (helper || disposed) return;
    if (!getHasDesktopPet() && !(desktopModeEverActive && getTrayOn())) {
      // 纯网页用户这是正常状态；只打一次避免刷屏。托盘关掉后这里也会命中：没人需要那个图标。
      if (!noDesktopSkipped) {
        noDesktopSkipped = true;
        log.info(
          `[oc-pet] 无桌面宠物（display 均为 web/none）且无需保留托盘（tray=${getTrayOn()}），已跳过桌宠启动`,
        );
      }
      return;
    }
    // 无图形显示环境（Linux 服务器 / 容器）：直接放弃，不探测、不拉起。
    if (!hasGraphicalDisplay()) {
      if (!displayWarned) {
        displayWarned = true;
        log.warn(
          '[oc-pet] 未检测到图形显示环境（DISPLAY/WAYLAND_DISPLAY 均为空），已跳过桌面宠物。' +
            '如需在服务器上启用桌面模式，请配置 Xvfb 后设置 OC_PET_DESKTOP_FORCE=1。',
        );
      }
      return;
    }
    const rune = resolveRunePath();
    if (rune) {
      launchHelper(rune);
      return;
    }
    log.warn(
      `[oc-pet] 未找到 Rune 桌宠可执行文件（包根=${PACKAGE_ROOT}，` +
        `OC_PET_RUNE_PATH=${process.env.OC_PET_RUNE_PATH ?? '(未设置)'}）；` +
        '请先构建 rune-pet（cargo build --release）或设置 OC_PET_RUNE_PATH',
    );
  };

  const stopHelper = (reason = 'settings-change'): void => {
    helper?.stop(reason);
    helper = undefined;
  };

  const stopHelperAndWait = async (reason: string): Promise<void> => {
    const old = helper;
    helper = undefined;
    await old?.stopAndWait(reason);
  };

  const animSubdirFor = (ext: string): string => (ext === '.mov' ? 'mov' : 'webm');

  const assetRootFor = (ext: string): string => join(PACKAGE_ROOT, 'assets', animSubdirFor(ext));

  const userRootFor = (ext: string): string => join(thumbUserRoot, animSubdirFor(ext));

  const markDisposed = (): void => {
    disposed = true;
  };

  return {
    startHelper,
    stopHelper,
    stopHelperAndWait,
    markDisposed,
    assetRootFor,
    userRootFor,
    isHelperRunning: () => Boolean(helper),
  };
}

/** DesktopSpawn的产出。 */
export type DesktopSpawn = ReturnType<typeof createDesktopSpawn>;
