import assert from "node:assert/strict"
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { test } from "node:test"

import type { PetRuntime } from "./daemon"
import type { WorkStatusReducer } from "./events"
import { createModelSync } from "./model-sync"

interface Posted {
  path: string
  body: Record<string, unknown>
}

interface Profile {
  protocol: string
  baseUrl: string
  model: string
}

test("model sync follows the active session, patches model/key, and survives config changes", async () => {
  let active: { providerID: string; id: string } | undefined = {
    providerID: "cmdc-wen",
    id: "deepseek/deepseek-v4.1-flash",
  }
  let resolveOk = true
  let settings: Record<string, unknown> = {
    hasKey: false,
    service: "custom",
    profiles: {},
    savedKeys: [],
  }
  const posted: Posted[] = []
  const logs: string[] = []

  const home = mkdtempSync(join(tmpdir(), "oc-pet-model-sync-"))
  mkdirSync(join(home, "dsh-pet"), { recursive: true })
  writeFileSync(
    join(home, "dsh-pet", "opencode-leases.json"),
    JSON.stringify({ sessions: [process.pid], spawnedBy: process.pid }),
  )

  const reducer = { activeModel: () => active } as unknown as WorkStatusReducer
  const logger = {
    debug: () => {},
    info: (message: string) => logs.push(message),
    warn: (message: string) => logs.push(message),
    error: (message: string) => logs.push(message),
  }
  const root = {
    async getJson<T>(_path: string): Promise<T> {
      return settings as unknown as T
    },
    async postJson<T>(path: string, body: Record<string, unknown>): Promise<T> {
      posted.push({ path, body })
      const service = (body.service as string | undefined) ?? (settings.service as string)
      const profiles = {
        ...(settings.profiles as Record<string, Profile>),
        ...(body.profiles as Record<string, Profile> | undefined),
      }
      const savedKeys = new Set((settings.savedKeys as string[] | undefined) ?? [])
      for (const key of Object.keys((body.keys as Record<string, string> | undefined) ?? {})) {
        savedKeys.add(key)
      }
      settings = {
        ...settings,
        ...body,
        service,
        profiles,
        savedKeys: [...savedKeys],
        baseUrl: profiles[service]?.baseUrl,
        hasKey: true,
      }
      return settings as unknown as T
    },
  }
  const resolve = (providerID: string, modelID: string) => {
    if (!resolveOk) return undefined
    const baseUrl =
      providerID === "opencode-go" || providerID === "opencode"
        ? "https://opencode.ai/zen/go/v1"
        : "https://api.commandcode.ai/provider/v1"
    return {
      providerID,
      model: modelID,
      baseUrl,
      apiKey: `key-${providerID}`,
      protocol: "openai-compatible" as const,
      oauth: false,
    }
  }

  const sync = createModelSync({
    context: { ui: { model: { current: () => active } } },
    home,
    runtime: {} as PetRuntime,
    root,
    reducer,
    logger,
    resolve,
  })

  try {
    await sync.syncOnce()
    assert.equal(posted.length, 1)
    const first = posted[0].body
    assert.equal(first.service, "commandcode")
    assert.deepEqual(first.profiles, {
      commandcode: {
        protocol: "openai-compatible",
        baseUrl: "https://api.commandcode.ai/provider/v1",
        model: "deepseek/deepseek-v4.1-flash",
      },
    })
    assert.deepEqual(first.keys, { COMMANDCODE_API_KEY: "key-cmdc-wen" })
    assert.equal("model" in first, false, "0.4.13 不再接受顶层 model")
    assert.equal("apiKey" in first, false, "0.4.13 不再接受顶层 apiKey")
    assert.equal("enabled" in first, false, "不再发送上游已删除的 enabled 字段")
    assert.equal(first.automaticWhispers, true)

    // 同一模型：不重复写
    await sync.syncOnce()
    assert.equal(posted.length, 1)

    // 同服务商/同 endpoint 换账号：只 patch 该服务商的 profile + 密钥
    active = { providerID: "cmdc-huan", id: "deepseek/deepseek-v4.1-flash" }
    await sync.syncOnce()
    assert.equal(posted.length, 2)
    assert.equal(posted[1].body.service, undefined)
    assert.deepEqual(posted[1].body.keys, { COMMANDCODE_API_KEY: "key-cmdc-huan" })
    assert.equal(
      (posted[1].body.profiles as Record<string, Profile>).commandcode.model,
      "deepseek/deepseek-v4.1-flash",
    )

    // 换服务商：带上 service，并把新的 profile / 密钥写进对应分栏
    active = { providerID: "opencode-go", id: "deepseek-v4.1-flash" }
    await sync.syncOnce()
    assert.equal(posted.length, 3)
    assert.equal(posted[2].body.service, "opencode-go")
    assert.deepEqual(posted[2].body.keys, { OPENCODE_GO_API_KEY: "key-opencode-go" })
    assert.deepEqual(
      (posted[2].body.profiles as Record<string, Profile>)["opencode-go"],
      {
        protocol: "openai-compatible",
        baseUrl: "https://opencode.ai/zen/go/v1",
        model: "deepseek-v4.1-flash",
      },
    )

    // 当前模型没有 key / provider 配置：不写、只告警一次
    resolveOk = false
    active = { providerID: "deepseek-official", id: "deepseek-chat" }
    await sync.syncOnce()
    await sync.syncOnce()
    assert.equal(posted.length, 3)
    assert.equal(logs.filter((line) => line.includes("缺少 provider 配置/凭据")).length, 1)
  } finally {
    sync.dispose()
    rmSync(home, { recursive: true, force: true })
  }
})
