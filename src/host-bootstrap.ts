// @ts-nocheck
/**
 * 原生 OpenCode server 插件里的桌宠宿主装配：
 * 把移植进本仓库的宿主逻辑（配置/状态/路由/桌面 Helper/轮询）接到 OpenCode server 上。
 * 不再有 standalone HTTP 服务/守护进程：OpenCode server 进程就是宿主，桌面窗通过 bridge 管道通信。
 */
import { join } from 'node:path';
import { createHostSetup } from './dsh/host/plugin/setup.ts';
import { createWorkStatusBridge } from './dsh/host/plugin/work-status-bridge.ts';
import { createPetLookup } from './dsh/host/plugin/pet-lookup.ts';
import { createChatMemory } from './dsh/host/plugin/chat-memory.ts';
import { createBalancePoll } from './dsh/host/plugin/balance-poll.ts';
import { createDesktopHelper } from './dsh/host/plugin/desktop-helper.ts';
import { createHttpRoute } from './dsh/host/plugin/http-route.ts';
import { registerLoops } from './dsh/host/plugin/loops.ts';
import { registerLifecycle } from './dsh/host/plugin/lifecycle.ts';
import { currentEnvironment, setCityProvider } from './dsh/host/environment.ts';
import { readAllConfig } from './dsh/host/config.ts';
import { TODO_FILE_NAME, TodoStore } from './dsh/host/todo/store.ts';
import { NOTE_FILE_NAME, NoteStore } from './dsh/host/note/store.ts';
import { ensureOpencodeGoProvider } from './dsh/host/balance/providers/opencode-go.ts';
import { ensureCommandCodeProvider } from './dsh/host/balance/providers/commandcode.ts';
import { ensureDeepseekOfficialProvider } from './dsh/host/balance/providers/deepseek-official.ts';
import { listBalanceProviders } from './dsh/host/balance/registry.ts';
import { listChatMemoryProviders } from './dsh/host/chat-memory-provider.ts';

export interface PetHostDeps {
  /** 由 OpenCode server / 自定义配置驱动的文本生成。 */
  generateText: (input: {
    provider?: string;
    model?: string;
    system: string;
    messages: Array<{ role: 'user' | 'assistant'; text: string }>;
    signal?: AbortSignal;
  }) => Promise<string>;
  /** 按凭证名解析余额查询所需的 key。 */
  resolveCredential: (ref: string, currentProvider?: string) => string | undefined;
  /** 余额查询使用的服务商 + key。 */
  resolveBalanceAuth: (
    provider: string | undefined,
    currentProvider: string | undefined,
  ) => { provider: string; apiKey: string } | undefined;
  /** 当前 AI 设置（自动碎碎念开关/间隔）。 */
  getWhisperPolicy: () => { enabled: boolean; intervalSec: number };
  logger?: { info?(message: string): void; warn?(message: string): void; error?(message: string): void; debug?(message: string): void };
  /** 桌面菜单「打开 AI 设置」触发。 */
  onOpenSettings?: () => void | Promise<void>
  /** 桌面设置弹窗（Rune 桌宠经 bridge 调用）：读取公开设置。 */
  getAiSettings?: () => Record<string, unknown>
  /** 保存 AI 设置并返回公开形态。 */
  saveAiSettings?: (input: unknown) => Record<string, unknown>
  /** 用草稿或已保存设置测试连接。 */
  testAi?: (input?: unknown) => Promise<Record<string, unknown>>
  /** 按协议向端点拉取可用模型（设置里的模型下拉）。 */
  discoverModels?: (input?: unknown) => Promise<Record<string, unknown>>
  /** 用已保存的服务商密钥查询余额（设置里的查询余额按钮）。 */
  queryAiBalance?: (input?: unknown) => Promise<Record<string, unknown>>;
  /** 是否拉起桌面 Helper（默认 true）。 */
  startDesktop?: boolean;
  /** 启动时的默认模型（在首次余额/碎碎念轮询之前写入）。 */
  initialModel?: { providerID: string; id: string };
}

export function bootstrapPetHost(deps: PetHostDeps) {
  const disposers = [];
  const services = new Map();
  let currentModel = deps.initialModel
    ? { provider: deps.initialModel.providerID, model: deps.initialModel.id }
    : { provider: '', model: '' };
  let rawHandlePetRoute;
  let openSettingsHandler;

  const logger = deps.logger ?? {
    info: (message) => console.log('[oc-pet]', message),
    warn: (message) => console.warn('[oc-pet]', message),
    error: (message) => console.error('[oc-pet]', message),
    debug: () => {},
  };

  const ctx = {
    logger,
    effect(fn) {
      try {
        const dispose = fn();
        if (typeof dispose === 'function') disposers.push(dispose);
        return dispose;
      } catch (error) {
        logger.warn?.(`初始化某项失败（已跳过）：${error instanceof Error ? error.message : String(error)}`);
        return undefined;
      }
    },
    provide(name, value) {
      services.set(name, value);
      return () => {
        if (services.get(name) === value) services.delete(name);
      };
    },
    get(name) {
      if (services.has(name)) return services.get(name);
      return ctx[name];
    },
    emit() {},
    on() {
      return () => {};
    },
    webServer: {
      get port() {
        return 1;
      },
      getOrigin() {
        return 'http://127.0.0.1:1';
      },
      register() {
        return () => {};
      },
    },
    connection: {
      authenticatedUrl(origin) {
        return `${String(origin).replace(/\/+$/, '')}/standalone-ai/`;
      },
    },
    commands: { register: () => () => {} },
    agentDefaultModel: {
      currentSelection: () => ({ provider: currentModel.provider, model: currentModel.model }),
    },
    credentials: {
      resolve: async (ref) => {
        const value = deps.resolveCredential(String(ref), currentModel.provider);
        return value ? { value } : undefined;
      },
    },
    standaloneAi: {
      isReady: () => true,
      balanceAuth: (provider) => deps.resolveBalanceAuth(provider, currentModel.provider),
      deepseekKey: () => deps.resolveCredential('DEEPSEEK_API_KEY', currentModel.provider) ?? '',
    },
    llm: {
      listProviders: () => [],
      listModels: async () => [],
      resolveModelInfo: async () => undefined,
      stream: () => ({
        [Symbol.asyncIterator]() {
          return {
            next: async () => {
              throw new Error('oc-pet: llm.stream 已由 ocPetGenerateText 替代');
            },
          };
        },
      }),
    },
    ocPetGenerateText: (input) => deps.generateText(input),
    ocPetWhisperPolicy: () => deps.getWhisperPolicy(),
  };

  const setup = createHostSetup(ctx);
  const {
    userRoot,
    log,
    configPaths,
    thumbUserRoot,
    memeDirsFor,
    standaloneAiPolicy,
    standaloneAiBalance,
    state,
    playback,
    workStatus,
    EXTERNAL_WORK_SESSION,
  } = setup;

  const workStatusBridge = createWorkStatusBridge({ state, workStatus, EXTERNAL_WORK_SESSION });
  const { publishWorkStatus, stopWorkStatusFlush } = workStatusBridge;
  const petLookup = createPetLookup({ state, configPaths });
  const { lock, sleep, sleepRefusalText } = petLookup;

  setCityProvider(() => {
    const city = readAllConfig(configPaths).main?.environmentCity;
    return typeof city === 'string' && city.trim() !== '' ? city.trim() : undefined;
  });

  const chatMemory = createChatMemory({ ctx, configPaths, log, memeDirsFor, playback, state, userRoot });
  const { lastWhisperAt, publishWhisper, publishSleepTalk, getActivePetId } = chatMemory;

  const balancePoll = createBalancePoll({ ctx, configPaths, getActivePetId, log, state, standaloneAiBalance });
  const { effectivePetList, balancePeriodSec, whisperPeriodSec, refreshBalance } = balancePoll;

  const todos = new TodoStore({ file: join(userRoot, TODO_FILE_NAME), log });
  const notes = new NoteStore({ file: join(userRoot, NOTE_FILE_NAME), log });

  ensureOpencodeGoProvider();
  ensureCommandCodeProvider();
  ensureDeepseekOfficialProvider();

  const desktopHelper = createDesktopHelper({
    configPaths,
    effectivePetList,
    log,
    thumbUserRoot,
    getHandlePetRoute: () => handlePetRoute,
  });
  const { startHelper, stopHelperAndWait, markDisposed, requestRestart, isHelperRunning } = desktopHelper;

  const voiceStub = {
    list: () => ({ voices: [] }),
    speak: async () => ({ ok: false, reason: 'unsupported', message: 'oc-pet 未启用语音合成' }),
  };
  const speechStub = {
    list: () => ({ providers: [] }),
    hear: async () => ({ ok: false, reason: 'unsupported', message: 'oc-pet 未启用语音识别' }),
  };

  const routeDeps = {
    ...setup,
    ...petLookup,
    ...workStatusBridge,
    ...chatMemory,
    ...balancePoll,
    ...desktopHelper,
    ctx,
    todos,
    notes,
    environment: (opts) =>
      currentEnvironment({
        force: opts?.fresh === true,
        ...(opts?.city === undefined ? {} : { city: opts.city }),
      }),
    voice: voiceStub,
    speech: speechStub,
    memory: { list: listChatMemoryProviders },
    balance: { list: listBalanceProviders },
  };

  const httpRoute = createHttpRoute(routeDeps);
  rawHandlePetRoute = httpRoute.handlePetRoute;

  const aiJson = (obj) => ({ kind: 'json', status: 200, obj });
  const parseJsonBody = (body) => {
    if (body === undefined || body === null || body === '') return undefined;
    try {
      return typeof body === 'string' ? JSON.parse(body) : body;
    } catch {
      return undefined;
    }
  };
  const handlePetRoute = async (rawUrl, method, body = undefined, signal = undefined) => {
    const path = String(rawUrl ?? '').split('?')[0];
    if (path.endsWith('/ai/settings/open')) {
      try {
        await openSettingsHandler?.();
      } catch (error) {
        log.warn?.(`[oc-pet] 打开 AI 设置失败：${error instanceof Error ? error.message : String(error)}`);
      }
      return aiJson({ ok: true });
    }
    // 桌宠原生 AI 设置弹窗的数据通道（走同一条 bridge/HTTP 路由）
    if (path.endsWith('/ai/settings/test') && method === 'POST') {
      try {
        const result = deps.testAi ? await deps.testAi(parseJsonBody(body)) : { ok: false, message: 'AI 设置尚未就绪' };
        return aiJson({ ok: result?.ok === true, ...result });
      } catch (error) {
        return aiJson({ ok: false, message: error instanceof Error ? error.message : String(error) });
      }
    }
    if (path.endsWith('/ai/settings/models') && method === 'POST') {
      try {
        const result = deps.discoverModels
          ? await deps.discoverModels(parseJsonBody(body))
          : { ok: false, code: 'input', message: '模型清单能力尚未就绪' };
        return aiJson(result);
      } catch (error) {
        return aiJson({ ok: false, code: 'input', message: error instanceof Error ? error.message : String(error) });
      }
    }
    if (path.endsWith('/ai/settings/balance') && method === 'POST') {
      try {
        const result = deps.queryAiBalance
          ? await deps.queryAiBalance(parseJsonBody(body))
          : { ok: false, provider: '', reason: 'unsupported' };
        return aiJson(result);
      } catch (error) {
        return aiJson({
          ok: false,
          provider: '',
          reason: 'fetch-error',
          message: error instanceof Error ? error.message : String(error),
        });
      }
    }
    if (path.endsWith('/ai/settings')) {
      try {
        if (method === 'GET') {
          const settings = deps.getAiSettings?.() ?? {};
          return aiJson({ ok: true, settings });
        }
        if (method === 'POST' || method === 'PUT') {
          const input = parseJsonBody(body);
          if (input === undefined) return aiJson({ ok: false, message: '请求体不是合法 JSON' });
          try {
            const settings = deps.saveAiSettings?.(input) ?? {};
            return aiJson({ ok: true, settings });
          } catch (error) {
            return aiJson({ ok: false, message: error instanceof Error ? error.message : String(error) });
          }
        }
        return { kind: 'json', status: 405, obj: { ok: false, message: 'method not allowed' } };
      } catch (error) {
        return aiJson({ ok: false, message: error instanceof Error ? error.message : String(error) });
      }
    }
    return rawHandlePetRoute(rawUrl, method, body, signal);
  };

  /** 通知 Rune 桌宠弹出原生 AI 设置窗口（写入 /state 的 sections.settings 信号）。 */
  const openDesktopSettings = () => {
    try {
      state.writeSection('settings', { action: 'open', ts: Date.now() });
    } catch (error) {
      log.warn?.(`[oc-pet] 写入设置弹窗信号失败：${error instanceof Error ? error.message : String(error)}`);
    }
  };

  registerLoops({
    ctx,
    balancePeriodSec,
    configPaths,
    lastWhisperAt,
    lock,
    log,
    pageVisibility: setup.pageVisibility,
    publishWhisper,
    publishSleepTalk,
    refreshBalance,
    sleep,
    standaloneAiPolicy,
    whisperPeriodSec,
  });

  registerLifecycle({
    ctx,
    lock,
    markDisposed,
    playback,
    state,
    stopHelperAndWait,
    stopWorkStatusFlush,
  });

  if (deps.startDesktop !== false) startHelper();

  return {
    ctx,
    setup,
    handlePetRoute,
    refreshBalance,
    workStatus,
    resolveActivePetId: balancePoll.resolveActivePetId,
    petDisplayName: balancePoll.petDisplayName,
    sleepRefusalText,
    setOpenSettingsHandler(handler) {
      openSettingsHandler = handler;
    },
    openDesktopSettings,
    isDesktopHelperRunning: () => {
      try {
        return isHelperRunning() === true;
      } catch {
        return false;
      }
    },
    setModel(provider, model) {
      currentModel = { provider: String(provider ?? ''), model: String(model ?? '') };
    },
    getModel: () => ({ ...currentModel }),
    startHelper,
    stopHelperAndWait,
    requestRestart,
    async dispose() {
      for (const dispose of disposers.splice(0).reverse()) {
        try {
          await dispose();
        } catch (error) {
          log.warn?.(`[oc-pet] 释放资源失败：${error instanceof Error ? error.message : String(error)}`);
        }
      }
    },
  };
}
