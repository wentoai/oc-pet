/**
 * OpenCode TUI 插件入口（./tui）：
 *   - 命令 /pet /pet-status /pet-stop /pet-balance /pet-whisper /pet-chat /pet-ai
 *   - AI 设置改为 OpenCode 原生弹窗（context.ui.dialog），不再打开浏览器设置页
 *   - 生命周期/桌面窗/事件/余额全部在 server 端插件（./），TUI 只做原生 UI 客户端
 */
import { Notifier } from "./notifier"
import { createTuiLogger } from "./pet-logger"
import { OcPetRpc } from "./rpc"

interface TuiContext {
  options?: Record<string, unknown>
  client: { rpc: (definition: unknown) => any }
  ui: {
    toast: { show: (input: { message: string; title?: string; variant?: "info" | "success" | "warning" | "error"; duration?: number }) => void }
    dialog: any
  }
  data?: {
    listen?: (fn: (event: { details?: any }) => void) => () => void
    on?: (name: string, fn: (event: any) => void) => () => void
    session?: { get?: (sessionID: string) => { title?: string } | undefined }
  }
  attention?: { notify?: (input: any) => Promise<unknown> }
  keymap?: { layer?: (factory: () => unknown) => unknown | (() => void) }
  app?: { version?: string }
  location?: { directory?: string }
}

function parsePositiveInt(value: string | undefined, fallback: number): number {
  const n = Number(String(value ?? "").trim())
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : fallback
}

const HELP_RPC = "桌宠服务端未加载：请把本插件加入 opencode.json 的 plugins（或 .opencode/plugins）后重载 OpenCode"

export default {
  id: "oc-pet.tui",
  async setup(rawContext: unknown): Promise<() => void> {
    const context = rawContext as TuiContext
    const logger = createTuiLogger()
    try {
      logger.info(
        `setup: location=${JSON.stringify(context.location ?? null)} ui=${JSON.stringify(Object.keys(context.ui ?? {}))} dialog=${JSON.stringify(Object.keys((context.ui as any)?.dialog ?? {}))} client=${JSON.stringify(Object.keys(context.client ?? {}))}`,
      )
    } catch (error) {
      logger.warn(`setup 诊断日志失败：${String(error)}`)
    }
    const toast = (
      message: string,
      variant: "info" | "success" | "warning" | "error" = "info",
      duration?: number,
    ): void => {
      try {
        context.ui.toast.show({ message, variant, ...(duration ? { duration } : {}) })
      } catch {
        // ignore
      }
    }

    const rpc = context.client.rpc(OcPetRpc)
    const call = async <T = Record<string, any>>(method: string, input: Record<string, unknown> = {}): Promise<T> => {
      try {
        // 必须显式带 location：TUI 客户端默认可能落到 server 的默认目录，那里未必加载了本插件
        const options = context.location ? { location: context.location } : undefined
        return (await rpc[method](input, options)) as T
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error)
        throw new Error(message.includes("rpc") ? HELP_RPC : message)
      }
    }

    const action = async (type: string, extra: Record<string, unknown> = {}) =>
      await call<Record<string, any>>("action", { type, ...extra })

    const openAiSettingsInner = async (): Promise<void> => {
      let current: Record<string, any>
      try {
        const response = await call<Record<string, any>>("settings")
        current = response.settings ?? {}
      } catch (error) {
        toast(error instanceof Error ? error.message : String(error), "error")
        return
      }

      const currentMode =
        current.mode === "custom"
          ? current.protocol === "anthropic"
            ? "custom-anthropic"
            : "custom-openai"
          : "follow"
      const mode = await context.ui.dialog.select({
        title: "桌宠 AI 设置 · 模型来源",
        current: currentMode,
        options: [
          {
            title: "跟随 OpenCode（推荐）",
            value: "follow",
            description: "使用当前会话/默认模型与 OpenCode 凭证，无需单独填 Key",
          },
          {
            title: "自定义 OpenAI 兼容服务",
            value: "custom-openai",
            description: "手动填写 Base URL / 模型 / API Key",
          },
          {
            title: "自定义 Anthropic 服务",
            value: "custom-anthropic",
            description: "手动填写 Base URL / 模型 / API Key",
          },
        ],
      })
      if (!mode) return

      const next: Record<string, unknown> = { ...current }
      if (mode === "follow") {
        next.mode = "follow"
      } else {
        next.mode = "custom"
        next.protocol = mode === "custom-anthropic" ? "anthropic" : "openai-compatible"
        const baseUrl = await context.ui.dialog.prompt({
          title: "AI 设置 · Base URL",
          description: next.protocol === "anthropic" ? "例如 https://api.anthropic.com" : "例如 https://api.deepseek.com/v1",
          placeholder: "https://...",
          value: String(current.baseUrl ?? ""),
        })
        if (baseUrl === undefined) return
        if (!String(baseUrl).trim()) {
          toast("Base URL 不能为空", "error")
          return
        }
        next.baseUrl = String(baseUrl).trim()

        const model = await context.ui.dialog.prompt({
          title: "AI 设置 · 模型",
          placeholder: "模型 id",
          value: String(current.model ?? ""),
        })
        if (model === undefined) return
        if (!String(model).trim()) {
          toast("模型不能为空", "error")
          return
        }
        next.model = String(model).trim()

        const apiKey = await context.ui.dialog.prompt({
          title: "AI 设置 · API Key",
          description: current.hasKey ? "已保存密钥；留空保持不变" : "请输入服务商 API Key",
          placeholder: current.hasKey ? "留空保持不变" : "sk-...",
          value: "",
        })
        if (apiKey === undefined) return
        if (String(apiKey).trim()) next.apiKey = String(apiKey).trim()
      }

      const intervalRaw = await context.ui.dialog.prompt({
        title: "AI 设置 · 自动碎碎念间隔（秒）",
        placeholder: "300",
        value: String(current.whisperIntervalSec ?? 300),
      })
      if (intervalRaw === undefined) return
      next.whisperIntervalSec = parsePositiveInt(String(intervalRaw), Number(current.whisperIntervalSec ?? 300))

      const maxTokensRaw = await context.ui.dialog.prompt({
        title: "AI 设置 · 最大输出 Token",
        placeholder: "1024",
        value: String(current.maxTokens ?? 1024),
      })
      if (maxTokensRaw === undefined) return
      next.maxTokens = parsePositiveInt(String(maxTokensRaw), Number(current.maxTokens ?? 1024))

      const autoWhisper = await context.ui.dialog.confirm({
        title: "AI 设置 · 自动碎碎念",
        message: "是否允许桌宠自动碎碎念？",
        label: { confirm: "开启", cancel: "关闭" },
      })
      if (autoWhisper === undefined) return
      next.automaticWhispers = autoWhisper === true

      try {
        const response = await call<Record<string, any>>("saveSettings", next)
        if (response.ok === false) {
          toast(`保存失败：${response.message ?? "unknown"}`, "error")
          return
        }
        toast("桌宠 AI 设置已保存", "success")
      } catch (error) {
        toast(`保存失败：${error instanceof Error ? error.message : String(error)}`, "error")
        return
      }

      const test = await context.ui.dialog.confirm({
        title: "测试 AI 连接",
        message: "设置已保存，是否立即测试一次连接？",
        label: { confirm: "测试", cancel: "完成" },
      })
      if (test === true) {
        toast("正在测试 AI 连接…")
        try {
          const result = await call<Record<string, any>>("testAi")
          toast(result.ok ? `连接成功：${result.text ?? "OK"}` : `连接失败：${result.message ?? "unknown"}`, result.ok ? "success" : "error", 6000)
        } catch (error) {
          toast(`连接失败：${error instanceof Error ? error.message : String(error)}`, "error", 6000)
        }
      }
    }

    let settingsDialogOpen = false
    const openAiSettings = async (): Promise<void> => {
      if (settingsDialogOpen) return
      settingsDialogOpen = true
      logger.info(
        `/pet-ai 打开：dialog=` +
          JSON.stringify(Object.keys((context.ui as any)?.dialog ?? {})) +
          ` rpc=` +
          typeof context.client?.rpc,
      )
      try {
        await openAiSettingsInner()
      } catch (error) {
        const message = error instanceof Error ? error.stack ?? error.message : String(error)
        logger.error(`/pet-ai 失败：` + message)
        toast(`打开 AI 设置失败：` + (error instanceof Error ? error.message : String(error)), "error", 8000)
      } finally {
        settingsDialogOpen = false
      }
    }
    const commands = [
      {
        id: "oc-pet.toggle",
        title: "桌宠：显示 / 隐藏",
        group: "桌宠",
        palette: true,
        slash: { name: "pet" },
        run: async (): Promise<void> => {
          try {
            const result = await action("toggleDisplay")
            toast(String(result.text ?? (result.ok ? "桌宠已切换" : "操作失败")), result.ok ? "success" : "error")
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error")
          }
        },
      },
      {
        id: "oc-pet.status",
        title: "桌宠：状态",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-status" },
        run: async (): Promise<void> => {
          try {
            const result = await action("state")
            const phase = result.state ?? "idle"
            const task = result.task ? ` · ${result.task}` : ""
            const model = result.model ? ` · ${result.model}` : ""
            toast(`桌宠 ${phase}${task}${model}｜会话 ${result.sessions ?? 0}`)
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error")
          }
        },
      },
      {
        id: "oc-pet.stop",
        title: "桌宠：停止",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-stop" },
        run: async (): Promise<void> => {
          try {
            const result = await action("stop")
            toast(String(result.text ?? "桌宠已停止"), result.ok ? "success" : "error")
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error")
          }
        },
      },
      {
        id: "oc-pet.balance",
        title: "桌宠：查看余额",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-balance" },
        run: async (): Promise<void> => {
          toast("正在查询余额…")
          try {
            const result = await action("balance")
            const text = result.ok ? result.text : [result.text, result.message].filter(Boolean).join("\n")
            toast(text || "余额查询失败", result.ok ? "success" : "error", 6000)
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error", 6000)
          }
        },
      },
      {
        id: "oc-pet.whisper",
        title: "桌宠：碎碎念一句",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-whisper" },
        run: async (): Promise<void> => {
          toast("正在生成…")
          try {
            const result = await action("whisper")
            toast(result.ok ? String(result.text ?? "") : `生成失败：${result.message ?? "unknown"}`, result.ok ? "success" : "error", 6000)
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error", 6000)
          }
        },
      },
      {
        id: "oc-pet.chat",
        title: "桌宠：对话",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-chat", arguments: true },
        run: async (input?: string): Promise<void> => {
          const text = String(input ?? "").trim()
          if (!text) {
            toast("用法：/pet-chat <想对桌宠说的话>")
            return
          }
          toast("正在回复…")
          try {
            const result = await action("chat", { text })
            toast(result.ok ? String(result.text ?? "") : `回复失败：${result.message ?? "unknown"}`, result.ok ? "success" : "error", 6000)
          } catch (error) {
            toast(error instanceof Error ? error.message : String(error), "error", 6000)
          }
        },
      },
      {
        id: "oc-pet.ai",
        title: "桌宠：AI 设置（模型/密钥）",
        group: "桌宠",
        palette: true,
        slash: { name: "pet-ai" },
        run: async (): Promise<void> => {
          try {
            const result = await action("openSettings")
            if (result.desktop === true) {
              toast("已在桌面打开 AI 设置")
              return
            }
          } catch (error) {
            logger.warn(`请求桌面 AI 设置失败：${String(error)}`)
          }
          // 桌宠未运行时退回 OpenCode 原生弹窗（保证仍能改设置）
          await openAiSettings()
        },
      },
    ]

    if (typeof context.keymap?.layer !== "function") {
      logger.warn("keymap 服务不可用，/pet 等命令未注册")
    } else {
      context.keymap.layer(() => ({ mode: "global", commands }))
      logger.info("已注册命令：/pet /pet-status /pet-stop /pet-balance /pet-whisper /pet-chat /pet-ai")
    }

    // 桌面右键菜单「打开 AI 设置」直接由 Rune 桌宠弹出原生设置小窗，不经过 TUI。

    // 系统通知：保持原行为（失焦时通过 attention.notify 弹真实系统通知）
    const notifier = new Notifier(context, logger)
    let stopListen: (() => void) | undefined
    try {
      if (typeof context.data?.listen === "function") {
        stopListen = context.data.listen((event) => {
          notifier.handle(event)
        })
      } else if (typeof context.data?.on === "function") {
        const names = [
          "permission.asked",
          "session.execution.succeeded",
          "session.execution.failed",
          "session.execution.interrupted",
          "session.compaction.failed",
        ]
        const stops = names.map((name) => context.data!.on!(name, (data) => notifier.handle({ details: { type: name, data } })))
        stopListen = () => stops.forEach((stop) => stop())
      }
    } catch (error) {
      logger.warn(`事件订阅失败：${String(error)}`)
    }

    return () => {
      try {
        stopListen?.()
      } catch {
        // ignore
      }
      logger.info("cleanup 完成")
    }
  },
}
