/**
 * OpenCode server 端插件（包根入口 ./）。
 *
 * OpenCode 会按 location 多次加载 server 插件（每个打开的项目/客户端一个实例），但桌面宠物
 * 全局只能有一只。这里用「本机 HTTP 宿主 + 锁/运行时文件」选出一个 owner 实例：
 *   - owner：装配桌宠宿主（配置/状态/路由/Rune 桌宠进程/轮询），并暴露本机控制口；
 *   - 其它实例：把事件 / RPC 转发给 owner，TUI 命令与 AI 设置在各 location 都可用；
 *   - owner 退出后，其它实例会在健康检查里自动重新选主。
 * 不再依赖 dsh-pet standalone / daemon / watchdog。
 */
import { createServer, type Server } from "node:http"
import { randomBytes } from "node:crypto"
import { appendFileSync, closeSync, existsSync, mkdirSync, openSync, readFileSync, unlinkSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { Plugin } from "@opencode/plugin"

import {
  builtinService,
  isServiceId,
  loadAiSettings,
  mergeLegacyAiSettings,
  normalizeAiSettings,
  publicAiSettings,
  sameEndpoint,
  saveAiSettings,
  serviceKeyName,
  type AiKeyName,
  type AiProtocol,
  type AiSettings,
} from "./ai-settings"
import { WorkStatusReducer } from "./events"
import { bootstrapPetHost } from "./host-bootstrap"
import { ensureOcPetDataDir, legacyDshPetDataDir } from "./pet-paths"
import { createPetAi, type ModelRef } from "./pet-ai"
import { authKeyFor, knownAuthProviderIDs, readGlobalConfig, refreshAuthExport } from "./opencode"
import { OcPetRpc } from "./rpc"
import { flattenPetList } from "./dsh/host/config.ts"
import { queryBalance } from "./dsh/host/balance/index.ts"
import { balanceBubbleView, toBalanceState } from "./dsh/shared/balance/index.ts"

interface JsonRouteResult {
  obj?: Record<string, any>
  body?: string
}

function routeJson(result: unknown): Record<string, any> {
  const value = result as JsonRouteResult | undefined
  if (value?.obj && typeof value.obj === "object") return value.obj
  return {}
}

function balanceTextOf(raw: unknown): { ok: boolean; text: string; message?: string } {
  const state = toBalanceState(raw)
  if (!state) return { ok: false, text: "余额数据无法解析" }
  const rows = balanceBubbleView(state)
  const text = rows.map((row) => row.text).filter(Boolean).join("\n") || "余额查询没有返回内容"
  if (state.ok) return { ok: true, text }
  return { ok: false, text, message: state.message ?? state.reason }
}

interface OwnerRuntime {
  pid: number
  port: number
  token: string
  startedAt: string
  ownerId: string
}

interface HostLock {
  pid: number
  at: number
  ownerId: string
}

const RUNTIME_FILE = "host-runtime.json"
const LOCK_FILE = "host.lock"

function makeLogger() {
  return {
    info: (message: string) => console.log(`[oc-pet] ${message}`),
    warn: (message: string) => console.warn(`[oc-pet] ${message}`),
    error: (message: string) => console.error(`[oc-pet] ${message}`),
    debug: (message: string) => {
      if (process.env.OC_PET_DEBUG === "1") console.log(`[oc-pet:debug] ${message}`)
    },
  }
}

function pidAlive(pid: number | undefined): boolean {
  if (!pid || pid <= 0) return false
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === "EPERM"
  }
}

function readJsonFile<T>(file: string): T | undefined {
  try {
    return JSON.parse(readFileSync(file, "utf8")) as T
  } catch {
    return undefined
  }
}

function writeJsonPrivate(file: string, value: unknown): void {
  const tmp = `${file}.${process.pid}.${Date.now()}.tmp`
  writeFileSync(tmp, JSON.stringify(value, null, 2), { encoding: "utf8", mode: 0o600 })
  try {
    writeFileSync(file, readFileSync(tmp))
    unlinkSync(tmp)
  } catch {
    writeFileSync(file, JSON.stringify(value, null, 2), { encoding: "utf8", mode: 0o600 })
    try {
      unlinkSync(tmp)
    } catch {
      // ignore
    }
  }
}

async function resolveDefaultModel(ctx: any): Promise<ModelRef | undefined> {
  try {
    const result = (await ctx.model.default()) as any
    const info = result?.data ?? result
    if (info && typeof info === "object") {
      const providerID = String(info.providerID ?? info.provider ?? "")
      const id = String(info.modelID ?? info.id ?? "")
      if (providerID && id) return { providerID, id }
    }
  } catch {
    // ignore
  }
  const raw = (readGlobalConfig() as any)?.model
  if (typeof raw === "string" && raw.includes("/")) {
    const slash = raw.indexOf("/")
    const providerID = raw.slice(0, slash)
    let id = raw.slice(slash + 1)
    const hash = id.indexOf("#")
    if (hash >= 0) id = id.slice(0, hash)
    if (providerID && id) return { providerID, id }
  }
  return undefined
}

function jsonSafe(value: unknown): Record<string, unknown> {
  return JSON.parse(JSON.stringify(value && typeof value === "object" ? value : {})) as Record<string, unknown>
}

class PetNode {
  readonly dataDir: string
  readonly settingsFile: string
  readonly runtimeFile: string
  readonly lockFile: string
  readonly ownerId = randomBytes(8).toString("hex")
  readonly zenSessionId = randomBytes(16).toString("hex")
  readonly logger = makeLogger()
  readonly reducer = new WorkStatusReducer()
  readonly seenEvents = new Set<string>()
  readonly seenOrder: string[] = []
  readonly rpcRegistrations = new Map<symbol, any>()

  aiSettings: AiSettings
  ctx: any
  options: unknown
  host?: any
  defaultModel?: ModelRef
  petAi: ReturnType<typeof createPetAi>

  owner?: OwnerRuntime
  isOwner = false
  ownerServer?: Server
  signalSeq = 0
  lastSignalSeq = 0

  lastWorkKey = ""
  lastModelKey = ""
  stopped = false
  pruning = false

  pruneTimer?: NodeJS.Timeout
  authTimer?: NodeJS.Timeout
  clientSignalTimer?: NodeJS.Timeout
  clientHealthTimer?: NodeJS.Timeout
  roleTask?: Promise<void>

  fileLog(message: string): void {
    try {
      appendFileSync(
        join(this.dataDir, "server.log"),
        `${new Date().toISOString()} [${this.ownerId}${this.isOwner ? ":owner" : ":client"}] ${message}\n`,
      )
    } catch {
      // ignore
    }
  }

  constructor(env: NodeJS.ProcessEnv) {
    const { dataDir, migrated } = ensureOcPetDataDir(env)
    env.OC_PET_DATA_DIR = dataDir
    mkdirSync(dataDir, { recursive: true })
    this.dataDir = dataDir
    this.settingsFile = join(dataDir, "ai-settings.json")
    this.runtimeFile = join(dataDir, RUNTIME_FILE)
    this.lockFile = join(dataDir, LOCK_FILE)
    this.aiSettings = loadAiSettings(this.settingsFile)
    // 首次/升级迁移：把旧 dsh-pet 的 standalone-ai.json（按服务商分栏的密钥与 profiles）并入新设置；
    // 模型来源保留当前值（新用户默认 follow），旧服务商配置与密钥不丢。
    try {
      const legacyAiFile = join(legacyDshPetDataDir(env), "standalone-ai.json")
      if (existsSync(legacyAiFile)) {
        const legacyRaw = JSON.parse(readFileSync(legacyAiFile, "utf8"))
        const merged = mergeLegacyAiSettings(this.aiSettings, legacyRaw)
        if (JSON.stringify(merged) !== JSON.stringify(this.aiSettings)) {
          this.aiSettings = saveAiSettings(this.settingsFile, merged, this.aiSettings)
          this.logger.info("已合并旧 dsh-pet standalone-ai.json 的 AI 服务商配置与密钥")
        }
      }
    } catch {
      // 旧配置损坏不阻塞启动
    }
    if (migrated.length) this.logger.info(`已从旧 dsh-pet 数据目录迁移：${migrated.join(", ")}`)

    this.petAi = this.makePetAi(() => this.aiSettings)
  }

  private makePetAi(settings: () => AiSettings) {
    return createPetAi({
      settings,
      openCodeGenerate: async (input) => {
        if (!this.ctx) throw new Error("OpenCode server 上下文尚未就绪")
        return (await this.ctx.experimental.generate.text(input as any)) as any
      },
      resolveModel: (provider, model) => (provider && model ? { providerID: provider, id: model } : undefined),
      defaultModel: () => this.defaultModel,
    })
  }

  getAiSettings(): Record<string, unknown> {
    return jsonSafe(publicAiSettings(this.aiSettings))
  }

  saveAiSettings(input: unknown): Record<string, unknown> {
    this.aiSettings = saveAiSettings(this.settingsFile, input, this.aiSettings)
    return jsonSafe(publicAiSettings(this.aiSettings))
  }

  private testSettingsFor(settings: AiSettings): AiSettings {
    if (settings.mode !== "custom") return settings
    // 连接探测只取极小的输出与 15 秒超时，避免测试时消耗大量额度或长时间等待
    return {
      ...settings,
      maxTokens: Math.max(1, Math.min(settings.maxTokens || 32, 32)),
      timeoutMs: Math.max(1000, Math.min(settings.timeoutMs || 15000, 15000)),
    }
  }

  private describeAiError(error: unknown): string {
    const raw = error instanceof Error ? error.message : String(error)
    if (/abort|timeout|timed out/i.test(raw)) {
      return "连接超时：请检查网络连通性或服务器状态，或适当调大超时时间"
    }
    if (/\b(401|403)\b/.test(raw)) return "身份验证失败 (HTTP 401/403)：请检查 API 密钥是否正确"
    if (/\b429\b/.test(raw)) return "请求受限或配额超限 (HTTP 429)：请检查 API 账户余额或调用频率"
    if (/\b404\b/.test(raw)) return "接口路径或模型不存在 (HTTP 404)：请检查接口地址（通常以 /v1 结尾）与模型名称"
    if (/ECONNREFUSED|fetch failed|ENOTFOUND/i.test(raw)) {
      return "无法连接到目标服务器：请检查地址与端口是否正确、服务器是否正在运行"
    }
    return `连接失败：${raw.slice(0, 300)}`
  }

  async testAi(rawInput?: unknown): Promise<Record<string, unknown>> {
    try {
      const hasDraft =
        !!rawInput &&
        typeof rawInput === "object" &&
        !Array.isArray(rawInput) &&
        Object.keys(rawInput as Record<string, unknown>).length > 0
      const draft = hasDraft ? normalizeAiSettings(rawInput, this.aiSettings) : this.aiSettings
      if (draft.mode === "custom") {
        if (!draft.baseUrl) return jsonSafe({ ok: false, message: "请先填写接口地址（Base URL）" })
        if (!draft.model) return jsonSafe({ ok: false, message: "请先填写模型名称" })
        if (!draft.apiKey) return jsonSafe({ ok: false, message: "请先填写 API 密钥" })
      }
      const testSettings = this.testSettingsFor(draft)
      const ai = hasDraft || draft !== this.aiSettings ? this.makePetAi(() => testSettings) : this.petAi
      const text = await ai.complete({
        provider: "",
        model: "",
        system: "你是一个测试助手，只回复 OK。",
        messages: [{ role: "user", text: "请回复 OK" }],
      })
      const reply = String(text ?? "").trim()
      return jsonSafe({
        ok: true,
        text: reply,
        message: reply ? "连接成功！模型响应正常。" : "连接成功！接口已成功响应。",
        reply: reply || "(模型返回了空白内容)",
      })
    } catch (error) {
      return jsonSafe({ ok: false, message: this.describeAiError(error) })
    }
  }

  /** 按协议向端点拉取模型列表（只读一次响应，不缓存、不落盘；用于设置里的模型下拉）。 */
  async discoverModels(rawInput?: unknown): Promise<Record<string, unknown>> {
    const input = rawInput && typeof rawInput === "object" && !Array.isArray(rawInput)
      ? (rawInput as Record<string, unknown>)
      : {}
    const serviceId = isServiceId(input.service) ? input.service : this.aiSettings.service
    const profile = this.aiSettings.profiles[serviceId] ?? { protocol: "openai-compatible" as AiProtocol, baseUrl: "", model: "" }
    const protocol: AiProtocol =
      input.protocol === "anthropic" || input.protocol === "openai-compatible"
        ? input.protocol
        : profile.protocol
    const rawBase = typeof input.baseUrl === "string" ? input.baseUrl.trim() : profile.baseUrl
    const typedKey = typeof input.apiKey === "string" ? input.apiKey.trim() : ""
    const apiKey = typedKey || this.aiSettings.keys[serviceKeyName(serviceId)] || ""
    const fail = (code: string, message: string) => jsonSafe({ ok: false, code, message })
    if (!rawBase) return fail("input", "请先填写接口地址（Base URL）")
    if (!apiKey) return fail("input", "请先填写 API 密钥")
    if (/[\s\\]/.test(rawBase)) return fail("input", "接口地址必须是 HTTP(S) 地址，且不能含账号、查询参数或片段")
    let base: string
    try {
      const parsed = new URL(rawBase)
      if (parsed.username || parsed.password || parsed.search || parsed.hash) {
        return fail("input", "接口地址必须是 HTTP(S) 地址，且不能含账号、查询参数或片段")
      }
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        return fail("input", "接口地址必须是 HTTP(S) 地址，且不能含账号、查询参数或片段")
      }
      base = (parsed.origin + parsed.pathname).replace(/\/+$/, "")
    } catch {
      return fail("input", "接口地址必须是 HTTP(S) 地址，且不能含账号、查询参数或片段")
    }
    const versioned = /\/v\d+$/.test(base)
    const candidate =
      protocol === "anthropic"
        ? [`${versioned ? base : `${base}/v1`}/models?limit=1000`]
        : versioned
          ? [`${base}/models`]
          : [`${base}/models`, `${base}/v1/models`]
    const def = builtinService(serviceId)
    const urls: string[] = []
    if (def?.modelsUrl && sameEndpoint(rawBase, def.baseUrl)) urls.push(def.modelsUrl)
    urls.push(...candidate)
    const headers: Record<string, string> = {
      accept: "application/json",
      ...(base.includes("opencode.ai/inference/go") ? { "x-opencode-session": this.zenSessionId } : {}),
    }
    if (protocol === "anthropic") {
      headers["x-api-key"] = apiKey
      headers["anthropic-version"] = "2023-06-01"
    } else {
      headers.authorization = `Bearer ${apiKey}`
    }
    const failureText: Record<string, string> = {
      input: "请先填写接口地址与 API 密钥",
      auth: "身份验证失败 (HTTP 401/403)：请检查 API 密钥是否正确",
      "rate-limit": "请求受限或配额超限 (HTTP 429)：请检查账户余额或调用频率",
      "not-found": "该地址下没有模型列表 (HTTP 404)：请检查地址是否以 /v1 结尾",
      contract: "端点返回的不是模型列表：请确认协议选择与服务商一致",
      timeout: "连接超时（10 秒未响应）：请检查网络连通性或服务器状态",
      network: "无法连接到目标服务器：请检查地址与端口是否正确",
      http: "接口返回了错误状态：请检查地址与凭据",
    }
    let lastCode = "http"
    for (const url of urls) {
      let response: Response
      try {
        response = await fetch(url, { method: "GET", headers, redirect: "error", signal: AbortSignal.timeout(10000) })
      } catch (error) {
        const code = error instanceof Error && /abort|timeout/i.test(error.message) ? "timeout" : "network"
        if (code === "network" && urls.indexOf(url) < urls.length - 1) {
          lastCode = code
          continue
        }
        return fail(code, failureText[code])
      }
      if (!response.ok) {
        const code =
          response.status === 404
            ? "not-found"
            : response.status === 401 || response.status === 403
              ? "auth"
              : response.status === 429
                ? "rate-limit"
                : "http"
        if (code === "not-found" && urls.indexOf(url) < urls.length - 1) {
          lastCode = code
          continue
        }
        return fail(code, failureText[code])
      }
      let text: string
      try {
        text = await response.text()
      } catch {
        return fail("contract", failureText.contract)
      }
      if (text.length > 1_000_000) return fail("contract", "端点返回的模型列表过大，请改用支持分页的地址")
      let payload: unknown
      try {
        payload = JSON.parse(text)
      } catch {
        return fail("contract", failureText.contract)
      }
      const root = payload && typeof payload === "object" ? (payload as Record<string, unknown>) : {}
      const asList = (value: unknown): unknown[] | undefined => {
        if (Array.isArray(value)) return value
        if (value && typeof value === "object") {
          const values = Object.values(value as Record<string, unknown>)
          return values.length > 0 ? values : undefined
        }
        return undefined
      }
      let entries = asList(root.data)
      if (!entries && root.data && typeof root.data === "object") {
        entries = asList((root.data as Record<string, unknown>).models)
      }
      if (!entries) entries = asList(root.models)
      if (!entries) return fail("contract", failureText.contract)
      const seen = new Set<string>()
      const models: Array<{ id: string; name: string }> = []
      for (const entry of entries) {
        if (!entry || typeof entry !== "object" || Array.isArray(entry)) continue
        const item = entry as Record<string, unknown>
        if (typeof item.id !== "string") continue
        const id = item.id.trim()
        if (!id || seen.has(id)) continue
        seen.add(id)
        const label = [item.name, item.display_name].find((v) => typeof v === "string" && v.trim() !== "")
        models.push({ id, name: typeof label === "string" ? label.trim() : id })
      }
      return jsonSafe({ ok: true, models })
    }
    return fail(lastCode, failureText[lastCode] ?? failureText.http)
  }

  async queryAiBalance(rawInput?: unknown): Promise<Record<string, unknown>> {
    const input = rawInput && typeof rawInput === "object" && !Array.isArray(rawInput)
      ? (rawInput as Record<string, unknown>)
      : {}
    const service = isServiceId(input.service) ? input.service : this.aiSettings.service
    if (service === "custom") {
      return jsonSafe({ ok: false, provider: service, reason: "unsupported", message: "该服务商不提供余额查询。" })
    }
    const key = this.aiSettings.keys[serviceKeyName(service)] ?? ""
    if (!key) {
      return jsonSafe({
        ok: false,
        provider: service,
        reason: "credential-missing",
        message: "缺少密钥：请先保存所选服务商的 API 密钥。",
      })
    }
    try {
      return jsonSafe(await queryBalance(service, async () => key))
    } catch (error) {
      return jsonSafe({
        ok: false,
        provider: service,
        reason: "fetch-error",
        message: error instanceof Error ? error.message : String(error),
      })
    }
  }

  // ---------- 余额凭证 ----------
  findProviderKey(provider: string): string | undefined {
    const id = provider.trim()
    if (!id) return undefined
    const env = process.env
    if (id === "commandcode" || id.startsWith("cmdc-")) {
      const direct = authKeyFor(id)
      if (direct) return direct
      if (id === "commandcode") {
        for (const candidate of knownAuthProviderIDs()) {
          if (candidate === "commandcode" || candidate.startsWith("cmdc-")) {
            const key = authKeyFor(candidate)
            if (key) return key
          }
        }
      }
      return env.COMMANDCODE_API_KEY || env.CUSTOM_API_KEY
    }
    if (id.startsWith("opencode")) return authKeyFor(id) ?? env.OPENCODE_GO_API_KEY ?? env.OPENCODE_API_KEY
    if (id.startsWith("deepseek")) return authKeyFor(id) ?? env.DEEPSEEK_API_KEY
    return authKeyFor(id)
  }

  resolveCredential(ref: string, currentProvider?: string): string | undefined {
    const env = process.env
    if (ref === "DEEPSEEK_API_KEY") return this.findProviderKey("deepseek-official") ?? env.DEEPSEEK_API_KEY
    if (ref === "OPENCODE_GO_API_KEY") return this.findProviderKey("opencode-go") ?? env.OPENCODE_GO_API_KEY
    if (ref === "COMMANDCODE_API_KEY") {
      if (currentProvider && (currentProvider === "commandcode" || currentProvider.startsWith("cmdc-"))) {
        const key = this.findProviderKey(currentProvider)
        if (key) return key
      }
      return this.findProviderKey("commandcode") ?? env.COMMANDCODE_API_KEY
    }
    return this.findProviderKey(ref)
  }

  resolveBalanceAuth(provider: string | undefined, currentProvider: string | undefined) {
    const wanted = String(provider ?? "").trim() || String(currentProvider ?? "").trim()
    if (!wanted) return undefined
    let keyProvider = wanted
    if (wanted === "commandcode" && currentProvider && (currentProvider === "commandcode" || currentProvider.startsWith("cmdc-"))) {
      keyProvider = currentProvider
    }
    const apiKey = this.resolveCredential(
      wanted.startsWith("deepseek")
        ? "DEEPSEEK_API_KEY"
        : wanted === "opencode-go" || wanted.startsWith("opencode")
          ? "OPENCODE_GO_API_KEY"
          : wanted === "commandcode" || wanted.startsWith("cmdc-")
            ? "COMMANDCODE_API_KEY"
            : wanted,
      keyProvider,
    )
    return { provider: wanted, apiKey: apiKey ?? "" }
  }

  // ---------- owner：桌宠宿主 ----------
  async startOwner(): Promise<void> {
    if (this.isOwner) return
    mkdirSync(this.dataDir, { recursive: true })
    await refreshAuthExport(true).catch(() => {})
    const resolvedDefault = await resolveDefaultModel(this.ctx)
    if (resolvedDefault) this.defaultModel = resolvedDefault

    this.host = bootstrapPetHost({
      logger: this.logger,
      startDesktop: (this.options as any)?.autoStartDesktop !== false,
      initialModel: this.defaultModel,
      generateText: (input) => this.petAi.complete(input),
      resolveCredential: (ref, provider) => this.resolveCredential(ref, provider),
      resolveBalanceAuth: (provider, current) => this.resolveBalanceAuth(provider, current),
      getWhisperPolicy: () => ({
        enabled: this.aiSettings.automaticWhispers && !this.stopped,
        intervalSec: this.aiSettings.whisperIntervalSec,
      }),
      onOpenSettings: () => {
        void this.openSettingsRequest()
      },
      getAiSettings: () => this.getAiSettings(),
      saveAiSettings: (input) => this.saveAiSettings(input),
      testAi: (input) => this.testAi(input),
      discoverModels: (input) => this.discoverModels(input),
      queryAiBalance: (input) => this.queryAiBalance(input),
    })
    this.host.setOpenSettingsHandler?.(() => this.openSettingsRequest())
    if (this.defaultModel) this.host.setModel(this.defaultModel.providerID, this.defaultModel.id)

    this.pruneTimer = setInterval(() => {
      if (this.reducer.prune(Date.now())) void this.pushWorkStatus()
    }, 2000)
    this.pruneTimer.unref?.()
    this.authTimer = setInterval(() => void refreshAuthExport().catch(() => {}), 60_000)
    this.authTimer.unref?.()

    const token = randomBytes(24).toString("hex")
    const server = createServer((req, res) => {
      void this.handleHttp(req, res).catch(() => {
        if (!res.headersSent) res.writeHead(500, { "content-type": "application/json" })
        res.end(JSON.stringify({ ok: false, message: "internal error" }))
      })
    })
    const port = await new Promise<number>((resolve, reject) => {
      server.once("error", reject)
      server.listen(0, "127.0.0.1", () => {
        server.off("error", reject)
        const addr = server.address()
        if (addr && typeof addr === "object") resolve(addr.port)
        else reject(new Error("无法分配本机端口"))
      })
    })
    this.ownerServer = server
    this.owner = {
      pid: process.pid,
      port,
      token,
      startedAt: new Date().toISOString(),
      ownerId: this.ownerId,
    }
    this.isOwner = true
    this.stopClientTimers()
    writeJsonPrivate(this.runtimeFile, this.owner)
    this.logger.info(`桌宠宿主已启动（owner=${this.ownerId} port=${port} location=${this.ctx?.location?.directory ?? "?"}）`)
  }

  async stopOwner(): Promise<void> {
    if (!this.isOwner) return
    this.isOwner = false
    if (this.pruneTimer) clearInterval(this.pruneTimer)
    if (this.authTimer) clearInterval(this.authTimer)
    this.pruneTimer = undefined
    this.authTimer = undefined
    const owner = this.owner
    this.owner = undefined
    if (this.ownerServer) {
      const server = this.ownerServer
      this.ownerServer = undefined
      await new Promise<void>((resolve) => {
        server.close(() => resolve())
        server.closeAllConnections?.()
      })
    }
    const runtime = readJsonFile<OwnerRuntime>(this.runtimeFile)
    if (runtime?.ownerId === this.ownerId) {
      try {
        unlinkSync(this.runtimeFile)
      } catch {
        // ignore
      }
    }
    const lock = readJsonFile<HostLock>(this.lockFile)
    if (lock?.ownerId === this.ownerId) {
      try {
        unlinkSync(this.lockFile)
      } catch {
        // ignore
      }
    }
    try {
      await this.host?.dispose?.()
    } catch (error) {
      this.logger.warn(`清理桌宠宿主失败：${String(error)}`)
    }
    this.host = undefined
    if (owner) this.logger.info(`桌宠宿主已停止（owner=${owner.ownerId}）`)
  }

  // ---------- owner：HTTP 控制口 ----------
  private authorized(req: any): boolean {
    return Boolean(this.owner && req.headers["x-oc-pet-token"] === this.owner.token)
  }

  private async readBody(req: any): Promise<string> {
    const chunks: any[] = []
    let size = 0
    for await (const chunk of req) {
      size += chunk.length
      if (size > 4 * 1024 * 1024) throw new Error("body too large")
      chunks.push(chunk)
    }
    return Buffer.concat(chunks).toString("utf8")
  }

  private async handleHttp(req: any, res: any): Promise<void> {
    const url = new URL(req.url ?? "/", "http://127.0.0.1")
    const send = (status: number, value: unknown): void => {
      res.writeHead(status, { "content-type": "application/json; charset=utf-8" })
      res.end(JSON.stringify(value))
    }
    if (url.pathname === "/health" && req.method === "GET") {
      const alive = Boolean(this.isOwner && this.owner)
      send(alive ? 200 : 503, { ok: alive, pid: process.pid, ownerId: this.ownerId })
      return
    }
    if (!this.authorized(req)) {
      send(403, { ok: false, message: "forbidden" })
      return
    }
    if (url.pathname === "/event" && req.method === "POST") {
      const body = await this.readBody(req)
      const event = JSON.parse(body || "null")
      await this.handleEventLocal(event)
      send(200, { ok: true })
      return
    }
    if (url.pathname === "/rpc" && req.method === "POST") {
      const body = await this.readBody(req)
      const payload = JSON.parse(body || "{}") as { method?: string; input?: unknown }
      const result = await this.handleRpcLocal(String(payload.method ?? ""), payload.input)
      send(200, result)
      return
    }
    if (url.pathname === "/signal" && req.method === "GET") {
      send(200, { ok: true, seq: this.signalSeq, pid: process.pid, ownerId: this.ownerId })
      return
    }
    if (url.pathname === "/signal/open-settings" && req.method === "POST") {
      await this.emitOpenSettings()
      send(200, { ok: true, seq: this.signalSeq })
      return
    }
    send(404, { ok: false, message: "not found" })
  }

  async ownerFetch(path: string, method = "GET", body?: unknown, timeoutMs = 3000): Promise<any> {
    const owner = this.owner
    if (!owner) throw new Error("no owner")
    const response = await fetch(`http://127.0.0.1:${owner.port}${path}`, {
      method,
      headers: {
        "x-oc-pet-token": owner.token,
        ...(body !== undefined ? { "content-type": "application/json" } : {}),
      },
      body: body !== undefined ? JSON.stringify(body) : undefined,
      signal: AbortSignal.timeout(timeoutMs),
    })
    if (!response.ok) throw new Error(`owner HTTP ${response.status}`)
    return await response.json()
  }

  async healthCheck(owner: OwnerRuntime, timeoutMs = 1500): Promise<boolean> {
    try {
      // 必须带 token 打一个受保护端点：仅凭 /health 无法发现「端口上还是旧实例、owner 状态已失效」
      // 的僵死 owner（之前热重载后出现 owner HTTP 403，但 /health 仍返回 ok）。
      const response = await fetch(`http://127.0.0.1:${owner.port}/signal`, {
        headers: { "x-oc-pet-token": owner.token },
        signal: AbortSignal.timeout(timeoutMs),
      })
      if (!response.ok) return false
      const body = (await response.json()) as { ok?: boolean; ownerId?: string; pid?: number }
      if (body.ok !== true) return false
      if (body.ownerId !== undefined && body.ownerId !== owner.ownerId) return false
      if (body.pid !== undefined && body.pid !== owner.pid) return false
      return true
    } catch {
      return false
    }
  }

  // ---------- owner：事件 / 工作状态 / RPC 实现 ----------
  async handleEventLocal(event: any): Promise<void> {
    if (!this.isOwner || !event || typeof event !== "object") return
    const dedupeKey =
      typeof event.id === "string" && event.id
        ? event.id
        : `${String(event.type ?? "")}|${(() => {
            try {
              return JSON.stringify(event.data ?? event.details ?? {})
            } catch {
              return String(Date.now())
            }
          })()}`
    if (this.seenEvents.has(dedupeKey)) return
    this.seenEvents.add(dedupeKey)
    this.seenOrder.push(dedupeKey)
    if (this.seenOrder.length > 800) {
      const old = this.seenOrder.shift()
      if (old) this.seenEvents.delete(old)
    }
    this.reducer.handle(event)
    await this.pushWorkStatus()
  }

  async pushWorkStatus(): Promise<void> {
    if (!this.isOwner || !this.host) return
    const snapshot = this.reducer.snapshot()
    const key = snapshot ? `${snapshot.state}|${snapshot.task ?? ""}` : "idle"
    if (key !== this.lastWorkKey) {
      this.lastWorkKey = key
      this.logger.debug(`work-status -> ${key}`)
      try {
        if (snapshot) {
          await this.host.handlePetRoute(
            "/dsh-pet-7340/work-status",
            "POST",
            JSON.stringify({ state: snapshot.state, ...(snapshot.task !== undefined ? { task: snapshot.task } : {}) }),
          )
        } else {
          await this.host.handlePetRoute("/dsh-pet-7340/work-status", "DELETE")
        }
      } catch (error) {
        this.logger.warn(`推送工作状态失败：${String(error)}`)
      }
    }
    const active = this.reducer.activeModel()
    const model = active ?? this.defaultModel
    if (model) {
      const modelKey = `${model.providerID}|${model.id}`
      if (modelKey !== this.lastModelKey) {
        this.lastModelKey = modelKey
        this.host.setModel(model.providerID, model.id)
      }
    }
  }

  async openSettingsRequest(): Promise<Record<string, unknown>> {
    const desktopRunning = this.host?.isDesktopHelperRunning?.() === true
    this.fileLog(`openSettingsRequest owner=${this.isOwner} desktopRunning=${desktopRunning}`)
    if (desktopRunning) {
      try {
        this.host?.openDesktopSettings?.()
        return { ok: true, desktop: true, text: "已打开桌面 AI 设置" }
      } catch (error) {
        this.logger.warn(`发送桌面 AI 设置信号失败：${String(error)}`)
      }
    }
    await this.emitOpenSettings()
    return { ok: true, desktop: false }
  }

  async emitOpenSettings(): Promise<void> {
    this.fileLog(`emitOpenSettings owner=${this.isOwner} registrations=${this.rpcRegistrations.size}`)
    if (this.isOwner) this.signalSeq += 1
    for (const registration of this.rpcRegistrations.values()) {
      try {
        await registration.events?.emit("openSettings", {})
      } catch (error) {
        this.logger.debug(`发送 openSettings 事件失败：${String(error)}`)
      }
    }
  }

  activePetId(): string {
    try {
      const id = this.host?.resolveActivePetId?.()
      if (id) return id
    } catch {
      // ignore
    }
    return "main"
  }

  async callHost(url: string, method = "POST", body?: string): Promise<Record<string, any>> {
    if (!this.host) return {}
    const result = await this.host.handlePetRoute(url, method, body)
    return routeJson(result)
  }

  async runAction(input: Record<string, unknown>): Promise<Record<string, unknown>> {
    const type = String(input.type ?? "")
    const petId = encodeURIComponent(this.activePetId())
    try {
      if (type === "signal") {
        return { ok: true, seq: this.signalSeq }
      }
      if (type === "openSettings") {
        return await this.openSettingsRequest()
      }
      if (type === "state") {
        const snapshot = this.reducer.snapshot()
        const model = this.host?.getModel?.() ?? { provider: "", model: "" }
        return {
          ok: true,
          version: "0.2.0",
          state: snapshot?.state ?? null,
          task: snapshot?.task ?? null,
          sessions: this.reducer.sessionCount,
          stopped: this.stopped,
          model: model.provider ? `${model.provider}/${model.model}` : "",
        }
      }
      if (type === "toggleDisplay") {
        if (this.stopped) {
          this.host.startHelper()
          this.stopped = false
          return { ok: true, text: "桌宠已显示", visible: true }
        }
        const config = await this.callHost("/dsh-pet-7340/config", "GET")
        const pets = flattenPetList(config as Record<string, Record<string, unknown>>)
        if (pets.length === 0) return { ok: false, text: "没有找到桌宠配置" }
        const visible = pets.some((pet) => pet.display === "desktop" || pet.display === "both")
        const display = visible ? "none" : "desktop"
        for (const pet of pets) {
          const id = typeof pet.id === "string" ? pet.id : ""
          if (!id) continue
          await this.callHost("/dsh-pet-7340/pet-display", "POST", JSON.stringify({ id, display }))
        }
        return { ok: true, text: visible ? "桌宠已隐藏" : "桌宠已显示", visible: !visible }
      }
      if (type === "stop") {
        this.stopped = true
        await this.host.stopHelperAndWait("tui-stop")
        return { ok: true, text: "桌宠已停止（输入 /pet 可再次显示）" }
      }
      if (type === "balance") {
        await refreshAuthExport(true).catch(() => {})
        await this.callHost(`/dsh-pet-7340/balance?pet=${petId}&surface=desktop`, "POST", "{}")
        const state = await this.callHost("/dsh-pet-7340/state", "GET")
        return balanceTextOf(state?.sections?.balance?.data)
      }
      if (type === "whisper") {
        const result = await this.callHost(`/dsh-pet-7340/whisper?pet=${petId}&surface=desktop`, "POST", "{}")
        return { ok: result.ok === true, text: String(result.text ?? ""), message: result.message ?? result.reason }
      }
      if (type === "chat") {
        const text = String(input.text ?? "").trim()
        if (!text) return { ok: false, text: "", message: "消息为空" }
        const result = await this.callHost(
          `/dsh-pet-7340/chat?pet=${petId}&surface=desktop`,
          "POST",
          JSON.stringify({ text }),
        )
        return { ok: result.ok === true, text: String(result.text ?? ""), message: result.message ?? result.reason }
      }
      return { ok: false, text: "", message: `未知操作：${type}` }
    } catch (error) {
      return { ok: false, text: "", message: error instanceof Error ? error.message : String(error) }
    }
  }

  async handleRpcLocal(method: string, rawInput: unknown): Promise<Record<string, unknown>> {
    const input = (rawInput ?? {}) as Record<string, unknown>
    try {
      if (method === "state") return jsonSafe(await this.runAction({ type: "state" }))
      if (method === "settings") {
        return jsonSafe({ ok: true, settings: publicAiSettings(this.aiSettings) })
      }
      if (method === "saveSettings") {
        return jsonSafe({ ok: true, settings: this.saveAiSettings(input) })
      }
      if (method === "testAi") {
        return jsonSafe(await this.testAi(input))
      }
      if (method === "action") return jsonSafe(await this.runAction(input))
      return jsonSafe({ ok: false, message: `未知 RPC 方法：${method}` })
    } catch (error) {
      return jsonSafe({ ok: false, message: error instanceof Error ? error.message : String(error) })
    }
  }

  // ---------- 选主 / 客户端 ----------
  async tryConnectExistingOwner(): Promise<boolean> {
    const runtime = readJsonFile<OwnerRuntime>(this.runtimeFile)
    if (!runtime || !runtime.port || !runtime.token) return false
    if (!(await this.healthCheck(runtime))) return false
    this.owner = runtime
    this.isOwner = false
    this.startClientTimers()
    return true
  }

  private acquireLock(): boolean {
    try {
      const fd = openSync(this.lockFile, "wx")
      const lock: HostLock = { pid: process.pid, at: Date.now(), ownerId: this.ownerId }
      writeFileSync(fd, JSON.stringify(lock))
      closeSync(fd)
      return true
    } catch {
      return false
    }
  }

  private async clearStaleLock(): Promise<void> {
    const lock = readJsonFile<HostLock>(this.lockFile)
    if (!lock) {
      try {
        unlinkSync(this.lockFile)
      } catch {
        // ignore
      }
      return
    }
    const ownerRuntime = readJsonFile<OwnerRuntime>(this.runtimeFile)
    const fresh = Date.now() - (lock.at ?? 0) < 2500
    const runtimeMatches = ownerRuntime && ownerRuntime.pid === lock.pid && ownerRuntime.ownerId === lock.ownerId
    let stale = !pidAlive(lock.pid) || (!runtimeMatches && !fresh)
    // 同进程旧插件实例/僵死 owner：锁超过宽限期且 runtime 健康检查不通 → 视为 stale
    if (!stale && runtimeMatches && !fresh && ownerRuntime) {
      stale = !(await this.healthCheck(ownerRuntime, 1000))
    }
    if (stale) {
      try {
        unlinkSync(this.lockFile)
      } catch {
        // ignore
      }
    }
  }

  async ensureOwner(): Promise<boolean> {
    if (this.isOwner) return true
    for (let attempt = 0; attempt < 8; attempt++) {
      if (await this.tryConnectExistingOwner()) return false
      if (this.acquireLock()) {
        // 清掉可能遗留的 runtime，再启动 owner
        await this.startOwner()
        return true
      }
      await this.clearStaleLock()
      await new Promise((resolve) => setTimeout(resolve, 250))
    }
    // 最后再尝试一次连接已有 owner
    if (await this.tryConnectExistingOwner()) return false
    throw new Error("无法选出桌宠宿主 owner")
  }

  async start(opencodeCtx: any, options: unknown): Promise<void> {
    this.ctx = opencodeCtx
    this.options = options
    await this.ensureOwner()
    this.fileLog(`started owner=${this.isOwner} location=${opencodeCtx?.location?.directory ?? "?"}`)
  }

  private startClientTimers(): void {
    this.stopClientTimers()
    this.clientSignalTimer = setInterval(() => {
      void (async () => {
        if (this.isOwner || !this.owner) return
        try {
          const result = await this.ownerFetch(`/signal?since=${this.lastSignalSeq}`, "GET", undefined, 1500)
          const seq = Number(result?.seq ?? 0)
          if (seq > this.lastSignalSeq) {
            this.lastSignalSeq = seq
            for (const registration of this.rpcRegistrations.values()) {
              try {
                await registration.events?.emit("openSettings", {})
              } catch {
                // ignore
              }
            }
          }
        } catch {
          // 健康检查循环会处理 owner 掉线
        }
      })()
    }, 1000)
    this.clientSignalTimer.unref?.()

    this.clientHealthTimer = setInterval(() => {
      void (async () => {
        if (this.isOwner || !this.owner || this.roleTask) return
        if (await this.healthCheck(this.owner)) return
        this.roleTask = (async () => {
          try {
            this.stopClientTimers()
            this.owner = undefined
            await this.ensureOwner()
          } catch (error) {
            this.logger.warn(`桌宠宿主重新选主失败：${String(error)}`)
            // 下个 tick 再试
            if (!this.isOwner) this.startClientTimers()
          } finally {
            this.roleTask = undefined
          }
        })()
      })()
    }, 2500)
    this.clientHealthTimer.unref?.()
  }

  private stopClientTimers(): void {
    if (this.clientSignalTimer) clearInterval(this.clientSignalTimer)
    if (this.clientHealthTimer) clearInterval(this.clientHealthTimer)
    this.clientSignalTimer = undefined
    this.clientHealthTimer = undefined
  }

  async handleIncomingEvent(event: any): Promise<void> {
    if (this.isOwner) {
      // owner 本地事件直接处理
      await this.handleEventLocal(event)
      return
    }
    try {
      if (this.roleTask) await this.roleTask
      await this.ownerFetch("/event", "POST", event, 3000)
    } catch {
      // owner 可能刚掉线：尝试重新选主后本地处理
      try {
        await this.ensureOwner()
        if (this.isOwner) await this.handleEventLocal(event)
      } catch {
        // ignore
      }
    }
  }

  async invokeRpc(method: string, input: unknown): Promise<Record<string, unknown>> {
    if (method === "action" && (input as any)?.type === "signal") {
      this.fileLog(`action signal owner=${this.isOwner}`)
    }
    if (this.isOwner) return await this.handleRpcLocal(method, input)
    try {
      if (this.roleTask) await this.roleTask
      if (!this.owner) await this.ensureOwner()
      if (this.isOwner) return await this.handleRpcLocal(method, input)
      const result = await this.ownerFetch("/rpc", "POST", { method, input }, 120_000)
      return result && typeof result === "object" ? result : jsonSafe({ ok: false, message: "空响应" })
    } catch (error) {
      try {
        await this.ensureOwner()
        if (this.isOwner) return await this.handleRpcLocal(method, input)
      } catch {
        // ignore
      }
      return jsonSafe({ ok: false, message: error instanceof Error ? error.message : String(error) })
    }
  }

  async stop(): Promise<void> {
    this.stopClientTimers()
    if (this.isOwner) await this.stopOwner()
    else this.owner = undefined
  }
}

export default Plugin.define({
  id: "oc-pet",
  async setup(opencodeCtx) {
    const node = new PetNode(process.env)
    await node.start(opencodeCtx, opencodeCtx.options)

    const token = Symbol("oc-pet-rpc")
    const registration = await opencodeCtx.rpc.register(OcPetRpc as any, {
      state: async () => (await node.invokeRpc("state", {})) as any,
      settings: async () => (await node.invokeRpc("settings", {})) as any,
      saveSettings: async (input: unknown) => (await node.invokeRpc("saveSettings", input)) as any,
      testAi: async () => (await node.invokeRpc("testAi", {})) as any,
      action: async (input: unknown) => (await node.invokeRpc("action", input)) as any,
    })
    node.rpcRegistrations.set(token, registration)

    const location = (opencodeCtx as any).location?.directory ?? ""
    node.logger.info(`setup location=${location} role=${node.isOwner ? "owner" : "client"}`)

    const controller = new AbortController()
    const eventsTask = (async () => {
      try {
        for await (const event of opencodeCtx.event.subscribe({ signal: controller.signal })) {
          await node.handleIncomingEvent(event)
        }
      } catch (error) {
        if (!controller.signal.aborted) node.logger.warn(`事件订阅结束：${String(error)}`)
      }
    })()

    return async () => {
      controller.abort()
      await eventsTask.catch(() => {})
      node.rpcRegistrations.delete(token)
      try {
        await registration.dispose?.()
      } catch {
        // ignore
      }
      await node.stop()
    }
  },
})
