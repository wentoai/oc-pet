import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { dirname } from "node:path"

export type AiMode = "follow" | "custom"
export type AiProtocol = "openai-compatible" | "anthropic"
export type AiServiceId = "custom" | "deepseek-official" | "opencode-go" | "commandcode"
export type AiKeyName = "DEEPSEEK_API_KEY" | "OPENCODE_GO_API_KEY" | "COMMANDCODE_API_KEY" | "CUSTOM_API_KEY"

export interface AiServiceDef {
  id: AiServiceId
  label: string
  keyName: AiKeyName
  protocol: AiProtocol
  baseUrl: string
  modelsUrl?: string
}

export interface AiServiceProfile {
  protocol: AiProtocol
  baseUrl: string
  model: string
}

export interface AiSettings {
  /** follow = 跟随 OpenCode 当前会话/默认模型与凭证；custom = 使用下方所选服务商。 */
  mode: AiMode
  /** 当前选中的服务商；custom 为自定义服务商。 */
  service: AiServiceId
  /** 当前服务商派生出的协议 / 地址 / 模型 / 密钥（供生成通道直接使用，不单独落盘）。 */
  protocol: AiProtocol
  baseUrl: string
  model: string
  apiKey: string
  /** 按服务商分开保存的密钥；只写不回显。 */
  keys: Record<AiKeyName, string>
  /** 按服务商分开保存的协议 / 地址 / 模型，切换服务商时回填。 */
  profiles: Record<AiServiceId, AiServiceProfile>
  /** 仅 DeepSeek 语音（TTS / ASR）单独使用的密钥。 */
  deepseekApiKey: string
  automaticWhispers: boolean
  whisperIntervalSec: number
  maxTokens: number
  timeoutMs: number
}

/** 服务商目录：首项是自定义，其后顺序即设置页下拉顺序。 */
export const AI_SERVICE_CATALOG: readonly AiServiceDef[] = [
  {
    id: "custom",
    label: "自定义",
    keyName: "CUSTOM_API_KEY",
    protocol: "openai-compatible",
    baseUrl: "",
  },
  {
    id: "deepseek-official",
    label: "DeepSeek 官方",
    keyName: "DEEPSEEK_API_KEY",
    protocol: "openai-compatible",
    baseUrl: "https://api.deepseek.com",
  },
  {
    id: "opencode-go",
    label: "opencode Go",
    keyName: "OPENCODE_GO_API_KEY",
    protocol: "openai-compatible",
    baseUrl: "https://opencode.ai/inference/go/openai/v1",
    modelsUrl: "https://opencode.ai/inference/go/v1/models",
  },
  {
    id: "commandcode",
    label: "commandcode",
    keyName: "COMMANDCODE_API_KEY",
    protocol: "openai-compatible",
    baseUrl: "https://api.commandcode.ai/provider/v1",
  },
]

export const AI_KEY_NAMES: readonly AiKeyName[] = [
  "DEEPSEEK_API_KEY",
  "OPENCODE_GO_API_KEY",
  "COMMANDCODE_API_KEY",
  "CUSTOM_API_KEY",
]

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
}

export function isServiceId(value: unknown): value is AiServiceId {
  return typeof value === "string" && AI_SERVICE_CATALOG.some((def) => def.id === value)
}

export function builtinService(id: string): AiServiceDef | undefined {
  return AI_SERVICE_CATALOG.find((def) => def.id !== "custom" && def.id === id)
}

export function serviceDef(id: string): AiServiceDef {
  return builtinService(id) ?? AI_SERVICE_CATALOG[0]
}

export function serviceKeyName(service: string): AiKeyName {
  return serviceDef(service).keyName
}

/** 地址归一：去首尾空白与尾斜杠，再抹掉末尾版本段，用于判断是否同一家。 */
export function sameEndpoint(left: string, right: string): boolean {
  const normalize = (value: string): string =>
    value
      .trim()
      .replace(/\/+$/, "")
      .replace(/\/v\d+$/i, "")
      .toLowerCase()
  if (normalize(left) === "" || normalize(right) === "") return false
  return normalize(left) === normalize(right)
}

function serviceForEndpoint(baseUrl: string): AiServiceDef | undefined {
  return AI_SERVICE_CATALOG.find((def) => def.id !== "custom" && sameEndpoint(baseUrl, def.baseUrl))
}

function emptyKeys(): Record<AiKeyName, string> {
  return {
    DEEPSEEK_API_KEY: "",
    OPENCODE_GO_API_KEY: "",
    COMMANDCODE_API_KEY: "",
    CUSTOM_API_KEY: "",
  }
}

function defaultProfiles(): Record<AiServiceId, AiServiceProfile> {
  const out = {} as Record<AiServiceId, AiServiceProfile>
  for (const def of AI_SERVICE_CATALOG) {
    out[def.id] = { protocol: def.protocol, baseUrl: def.baseUrl, model: "" }
  }
  return out
}

function derive(stored: Omit<AiSettings, "protocol" | "baseUrl" | "model" | "apiKey">): AiSettings {
  const profile = stored.profiles[stored.service] ?? { protocol: "openai-compatible", baseUrl: "", model: "" }
  return {
    ...stored,
    protocol: profile.protocol,
    baseUrl: profile.baseUrl,
    model: profile.model,
    apiKey: stored.keys[serviceKeyName(stored.service)] ?? "",
  }
}

export const DEFAULT_AI_SETTINGS: AiSettings = derive({
  mode: "follow",
  service: "custom",
  keys: emptyKeys(),
  profiles: defaultProfiles(),
  deepseekApiKey: "",
  automaticWhispers: true,
  whisperIntervalSec: 300,
  maxTokens: 1024,
  timeoutMs: 30000,
})

function clampInt(value: unknown, fallback: number, min: number, max: number): number {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, Math.floor(n)))
}

function cleanKey(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined
  const trimmed = value.trim()
  if (!trimmed || /[\s\u0000-\u001f\u007f]/.test(trimmed)) return undefined
  return trimmed
}

function cleanString(value: unknown, fallback: string): string {
  if (typeof value !== "string") return fallback
  return value.trim().replace(/[\u0000-\u001f\u007f]/g, "")
}

function normalizeProfile(
  input: unknown,
  fallback: AiServiceProfile,
): AiServiceProfile {
  const raw = isRecord(input) ? input : {}
  const protocol: AiProtocol =
    raw.protocol === "anthropic" || raw.protocol === "openai-compatible" ? raw.protocol : fallback.protocol
  const baseUrl = typeof raw.baseUrl === "string" ? cleanString(raw.baseUrl, fallback.baseUrl) : fallback.baseUrl
  const model = typeof raw.model === "string" ? cleanString(raw.model, fallback.model) : fallback.model
  return { protocol, baseUrl, model }
}

/**
 * 校验并合并设置。同时兼容：
 *  - 新分栏形态：{ mode, service, keys, profiles, ... }（桌面设置弹窗）；
 *  - 旧扁平形态：{ mode, protocol, baseUrl, model, apiKey, ... }（旧版 ai-settings.json / TUI 原生弹窗）。
 * 未提供的字段沿用上一份设置；空密钥永不覆盖已保存的密钥（只有 clearKey/clearDeepseekKey 才清空）。
 */
export function normalizeAiSettings(input: unknown, previous?: AiSettings): AiSettings {
  const raw = isRecord(input) ? input : {}
  const base = previous ?? DEFAULT_AI_SETTINGS
  const hasStructured = isRecord(raw.keys) || isRecord(raw.profiles) || typeof raw.service === "string"
  const hasLegacyFlat =
    typeof raw.protocol === "string" ||
    typeof raw.baseUrl === "string" ||
    typeof raw.model === "string" ||
    typeof raw.apiKey === "string"

  let mode: AiMode = base.mode
  if (raw.mode === "custom") mode = "custom"
  else if (raw.mode === "follow") mode = "follow"

  let service: AiServiceId = base.service
  if (isServiceId(raw.service)) service = raw.service
  else if (!previous && !hasStructured) {
    // 旧版扁平配置：按接口地址反查内置服务商，找不到就落到自定义。
    const matched = serviceForEndpoint(typeof raw.baseUrl === "string" ? raw.baseUrl : "")
    service = matched?.id ?? "custom"
  }

  const keys: Record<AiKeyName, string> = { ...base.keys }
  const profiles = {} as Record<AiServiceId, AiServiceProfile>
  for (const def of AI_SERVICE_CATALOG) {
    profiles[def.id] = { ...(base.profiles[def.id] ?? { protocol: def.protocol, baseUrl: def.baseUrl, model: "" }) }
  }

  if (isRecord(raw.keys)) {
    for (const name of AI_KEY_NAMES) {
      const key = cleanKey(raw.keys[name])
      if (key) keys[name] = key
    }
  }
  if (isRecord(raw.profiles)) {
    for (const def of AI_SERVICE_CATALOG) {
      if (isRecord(raw.profiles[def.id])) {
        profiles[def.id] = normalizeProfile(raw.profiles[def.id], profiles[def.id])
      }
    }
  }

  // 扁平字段（旧配置 / TUI 原生弹窗）作用于当前服务商；新分栏弹窗不会提交这些顶层字段。
  if (hasLegacyFlat) {
    const currentProfile = profiles[service]
    if (raw.protocol === "anthropic" || raw.protocol === "openai-compatible") {
      currentProfile.protocol = raw.protocol
    }
    if (typeof raw.baseUrl === "string") currentProfile.baseUrl = cleanString(raw.baseUrl, currentProfile.baseUrl)
    if (typeof raw.model === "string") currentProfile.model = cleanString(raw.model, currentProfile.model)
    const flatKey = cleanKey(raw.apiKey)
    if (flatKey) keys[serviceKeyName(service)] = flatKey
  }

  if (raw.clearKey === true) keys[serviceKeyName(service)] = ""

  let deepseekApiKey = base.deepseekApiKey
  if (raw.clearDeepseekKey === true) deepseekApiKey = ""
  else {
    const nextDeepseek = cleanKey(raw.deepseekApiKey)
    if (nextDeepseek) deepseekApiKey = nextDeepseek
  }

  const stored = {
    mode,
    service,
    keys,
    profiles,
    deepseekApiKey,
    automaticWhispers:
      typeof raw.automaticWhispers === "boolean" ? raw.automaticWhispers : base.automaticWhispers,
    whisperIntervalSec: clampInt(raw.whisperIntervalSec, base.whisperIntervalSec, 10, 86_400),
    maxTokens: clampInt(raw.maxTokens, base.maxTokens, 1, 131_072),
    timeoutMs: clampInt(raw.timeoutMs, base.timeoutMs, 1000, 300_000),
  }
  return derive(stored)
}

/**
 * 合并原 dsh-pet 的 standalone-ai.json：保留当前选择的模型来源（默认 follow），
 * 同时把旧版按服务商保存的密钥 / profiles 补进新配置；当前文件里已经配置过的项优先。
 */
export function mergeLegacyAiSettings(current: AiSettings, legacyInput: unknown): AiSettings {
  const legacy = normalizeAiSettings(legacyInput)
  const hasCurrentKeys = AI_KEY_NAMES.some((name) => (current.keys[name] ?? "").length > 0)
  const defaults = defaultProfiles()
  const keys = { ...legacy.keys }
  for (const name of AI_KEY_NAMES) {
    if (current.keys[name]) keys[name] = current.keys[name]
  }
  const profiles = {} as Record<AiServiceId, AiServiceProfile>
  for (const def of AI_SERVICE_CATALOG) {
    const cur = current.profiles[def.id] ?? { ...defaults[def.id] }
    const untouched =
      cur.model === "" &&
      (cur.baseUrl === "" || sameEndpoint(cur.baseUrl, defaults[def.id].baseUrl)) &&
      cur.protocol === defaults[def.id].protocol
    profiles[def.id] = untouched ? { ...legacy.profiles[def.id] } : { ...cur }
  }
  const service = hasCurrentKeys ? current.service : legacy.service
  const merged: AiSettings = {
    ...current,
    service,
    keys,
    profiles,
    deepseekApiKey: current.deepseekApiKey || legacy.deepseekApiKey,
  }
  return derive({
    mode: current.mode,
    service: merged.service,
    keys: merged.keys,
    profiles: merged.profiles,
    deepseekApiKey: merged.deepseekApiKey,
    automaticWhispers: current.automaticWhispers,
    whisperIntervalSec: current.whisperIntervalSec,
    maxTokens: current.maxTokens,
    timeoutMs: current.timeoutMs,
  })
}

/** 落盘形态：去掉派生字段，避免密钥在文件里出现两份。 */
function storedAiSettings(settings: AiSettings): Record<string, unknown> {
  const { protocol: _protocol, baseUrl: _baseUrl, model: _model, apiKey: _apiKey, ...stored } = settings
  void _protocol
  void _baseUrl
  void _model
  void _apiKey
  return stored as unknown as Record<string, unknown>
}

export function loadAiSettings(file: string): AiSettings {
  try {
    if (existsSync(file)) {
      return normalizeAiSettings(JSON.parse(readFileSync(file, "utf8")))
    }
  } catch {
    // 文件损坏时回退默认值
  }
  return normalizeAiSettings({})
}

export function saveAiSettings(file: string, input: unknown, previous?: AiSettings): AiSettings {
  const next = normalizeAiSettings(input, previous)
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, JSON.stringify(storedAiSettings(next), null, 2), { encoding: "utf8", mode: 0o600 })
  try {
    chmodSync(file, 0o600)
  } catch {
    // Windows 上忽略权限位
  }
  return next
}

/** 给 RPC / 设置弹窗的公开形态：不把明文 key 回传给客户端，形状对齐原 dsh-pet AI 设置。 */
export function publicAiSettings(settings: AiSettings): Record<string, unknown> {
  const { apiKey, keys, deepseekApiKey, ...rest } = settings
  return {
    ...rest,
    profiles: Object.fromEntries(
      Object.entries(settings.profiles).map(([id, profile]) => [id, { ...profile }]),
    ),
    services: AI_SERVICE_CATALOG.map((def) => ({ ...def })),
    savedKeys: AI_KEY_NAMES.filter((name) => (keys[name] ?? "").length > 0),
    hasKey: apiKey.length > 0,
    hasDeepseekKey: deepseekApiKey.length > 0,
  }
}
