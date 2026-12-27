import { existsSync, mkdirSync, copyFileSync } from "node:fs"
import { homedir } from "node:os"
import { join } from "node:path"

/** oc-pet 自己的数据根（不再依赖 DSH_HOME）：<XDG_CONFIG_HOME|~/.config>/opencode/oc-pet。 */
export function ocPetDataDir(env: NodeJS.ProcessEnv = process.env): string {
  const xdg = env.XDG_CONFIG_HOME?.trim()
  const base = xdg || join(env.USERPROFILE || env.HOME || homedir(), ".config")
  return env.OC_PET_DATA_DIR?.trim() || join(base, "opencode", "oc-pet")
}

/** 旧版 dsh-pet 的默认数据目录，仅用于一次性迁移配置与数据。 */
export function legacyDshPetDataDir(env: NodeJS.ProcessEnv = process.env): string {
  const home = env.DSH_HOME?.trim() || join(env.USERPROFILE || env.HOME || homedir(), ".dsh")
  return join(home, "dsh-pet")
}

const MIGRATE_FILES = ["main-config.jsonc", "main-config.json", "memory.json", "todos.json", "notes.json"]

/** 首次运行：把旧 dsh-pet 里的用户配置/记忆/待办/笔记复制过来（不删除旧数据）。 */
export function ensureOcPetDataDir(env: NodeJS.ProcessEnv = process.env): { dataDir: string; migrated: string[] } {
  const dataDir = ocPetDataDir(env)
  mkdirSync(dataDir, { recursive: true })
  const legacy = legacyDshPetDataDir(env)
  const migrated: string[] = []
  for (const name of MIGRATE_FILES) {
    const from = join(legacy, name)
    const to = join(dataDir, name)
    if (!existsSync(to) && existsSync(from)) {
      try {
        copyFileSync(from, to)
        migrated.push(name)
      } catch {
        // 迁移失败不阻塞启动
      }
    }
  }
  // 旧用户自定义动画/表情包目录（可选）
  for (const dir of ["main-animation", "memes", "pic"]) {
    const from = join(legacy, dir)
    if (existsSync(from)) {
      // 不整目录复制（可能很大/被用户管），只在需要时由 userRoot 路径回落；这里仅保留默认行为
    }
  }
  return { dataDir, migrated }
}
