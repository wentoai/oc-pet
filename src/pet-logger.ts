import { appendFileSync, mkdirSync } from "node:fs"
import { join } from "node:path"
import { ocPetDataDir } from "./pet-paths"

export interface Logger {
  debug(message: string): void
  info(message: string): void
  warn(message: string): void
  error(message: string): void
}

/** TUI 插件轻量日志：优先写到 oc-pet 数据目录的 opencode-adapter.log，失败静默退化。 */
export function createTuiLogger(): Logger {
  const file = join(ocPetDataDir(), "opencode-adapter.log")
  try {
    mkdirSync(ocPetDataDir(), { recursive: true })
  } catch {
    // ignore
  }
  const write = (level: string, message: string): void => {
    try {
      appendFileSync(file, `${new Date().toISOString()} [${level}] ${message}\n`)
    } catch {
      // ignore
    }
  }
  return {
    debug: (message) => write("debug", message),
    info: (message) => write("info", message),
    warn: (message) => write("warn", message),
    error: (message) => write("error", message),
  }
}
