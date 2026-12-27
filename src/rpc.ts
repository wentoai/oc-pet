import { Rpc } from "@opencode/plugin/rpc"

/** 宽松对象 schema：typing 里 JSON Schema 推成 unknown，调用方各自收窄。 */
const objectSchema = { type: "object", additionalProperties: true } as const

export const OcPetRpc = Rpc.define({
  id: "oc-pet",
  methods: {
    state: { input: objectSchema, output: objectSchema },
    settings: { input: objectSchema, output: objectSchema },
    saveSettings: { input: objectSchema, output: objectSchema },
    testAi: { input: objectSchema, output: objectSchema },
    action: { input: objectSchema, output: objectSchema },
  },
  events: {
    openSettings: { schema: objectSchema },
  },
})
