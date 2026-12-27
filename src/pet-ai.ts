import { randomUUID } from "node:crypto"

import type { AiSettings } from "./ai-settings"

/** opencode Go 推理接口要求稳定会话头；进程内一份即可。 */
const OPENCODE_SESSION_ID = randomUUID()

export interface PetMessage {
  role: "user" | "assistant"
  text: string
}

export interface PetGenerateInput {
  provider?: string
  model?: string
  system: string
  messages: readonly PetMessage[]
  signal?: AbortSignal
}

export interface ModelRef {
  providerID: string
  id: string
}

export type OpenCodeGenerateText = (input: {
  prompt: string
  model?: { providerID: string; id: string }
}) => Promise<{ text?: string } | string>

export interface PetAiDeps {
  settings: () => AiSettings
  openCodeGenerate: OpenCodeGenerateText
  resolveModel: (provider: string, model: string) => ModelRef | undefined
  defaultModel: () => ModelRef | undefined
}

function buildPrompt(system: string, messages: readonly PetMessage[]): string {
  const lines: string[] = []
  if (system.trim()) lines.push(system.trim())
  for (const message of messages) {
    const label = message.role === "user" ? "用户" : "桌宠"
    lines.push(`${label}：${message.text}`)
  }
  return lines.join("\n\n")
}

function contentText(content: unknown): string {
  if (typeof content === "string") return content
  if (Array.isArray(content)) {
    return content
      .map((part) => {
        if (typeof part === "string") return part
        if (part && typeof part === "object") {
          const value = part as { text?: unknown; content?: unknown }
          if (typeof value.text === "string") return value.text
          if (typeof value.content === "string") return value.content
        }
        return ""
      })
      .join("")
  }
  return ""
}

/**
 * 桌宠 AI 生成入口：
 *  - follow：交给 OpenCode server 的 ctx.experimental.generate.text，复用当前模型、凭证与 OAuth 处理；
 *  - custom：按设置里的协议（OpenAI 兼容 / Anthropic）直接请求用户填写的服务商。
 */
export function createPetAi(deps: PetAiDeps) {
  async function complete(input: PetGenerateInput): Promise<string> {
    const settings = deps.settings()

    if (settings.mode === "follow") {
      const prompt = buildPrompt(input.system, input.messages)
      let model: ModelRef | undefined
      if (input.provider && input.model) {
        model = deps.resolveModel(input.provider, input.model)
      }
      model ??= deps.defaultModel()
      const result = await deps.openCodeGenerate({ prompt, ...(model ? { model } : {}) })
      const text = typeof result === "string" ? result : String(result?.text ?? "")
      if (!text.trim()) throw new Error("模型未返回文本")
      return text.trim()
    }

    if (!settings.baseUrl || !settings.model) throw new Error("自定义 AI 设置缺少 Base URL 或模型")
    const timeout = AbortSignal.timeout(Math.max(1000, settings.timeoutMs || 30_000))
    const signal = input.signal ? AbortSignal.any([input.signal, timeout]) : timeout
    const base = settings.baseUrl.replace(/\/+$/, "")

    if (settings.protocol === "anthropic") {
      const response = await fetch(`${base}/messages`, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          "x-api-key": settings.apiKey,
          "anthropic-version": "2023-06-01",
        },
        body: JSON.stringify({
          model: settings.model,
          max_tokens: settings.maxTokens || 1024,
          system: input.system,
          messages: input.messages.map((m) => ({ role: m.role, content: m.text })),
        }),
        signal,
      })
      if (!response.ok) throw new Error(`Anthropic HTTP ${response.status} ${(await response.text()).slice(0, 200)}`)
      const body = (await response.json()) as { content?: unknown }
      const text = contentText(body.content).trim()
      if (!text) throw new Error("模型未返回文本")
      return text
    }

    if (!settings.apiKey) throw new Error("自定义 AI 设置缺少 API Key")
    const extraHeaders: Record<string, string> =
      settings.service === "opencode-go" || /opencode\.ai\/inference\/go/.test(base)
        ? { "x-opencode-session": OPENCODE_SESSION_ID, "user-agent": "oc-pet/0.2.0" }
        : {}
    const response = await fetch(`${base}/chat/completions`, {
      method: "POST",
      headers: {
        "content-type": "application/json",
        authorization: `Bearer ${settings.apiKey}`,
        ...extraHeaders,
      },
      body: JSON.stringify({
        model: settings.model,
        temperature: 1,
        max_tokens: settings.maxTokens || 1024,
        messages: [
          ...(input.system.trim() ? [{ role: "system", content: input.system }] : []),
          ...input.messages.map((m) => ({ role: m.role, content: m.text })),
        ],
      }),
      signal,
    })
    if (!response.ok) throw new Error(`AI HTTP ${response.status} ${(await response.text()).slice(0, 200)}`)
    const body = (await response.json()) as { choices?: Array<{ message?: { content?: unknown } }> }
    const text = contentText(body.choices?.[0]?.message?.content).trim()
    if (!text) throw new Error("模型未返回文本")
    return text
  }

  return { complete }
}
