// @ts-nocheck
/**
 * 桌宠子进程的公开出口：管道协议、启动停止与重启策略。
 *
 * 只做再导出，不含逻辑；子模块按变化原因分居 ./helper/。
 * 必须始终成立：模块外只经本文件使用桌宠子进程能力，不得旁路拉起进程。
 * @module oc-pet/src/host/helper-process
 */
export { dshHomeDir, ocPetDataRoot, petDataDir } from './dsh-home.ts';
export { BRIDGE_PREFIX } from './helper/bridge.ts';
export type { BridgeHandler, BridgeRequest, BridgeResponse } from './helper/bridge.ts';
export {
  HELPER_STABLE_MS,
  HELPER_STOP_GRACE_MS,
  HELPER_STOP_TIMEOUT_MS,
  crashLoopAdvice,
  describeExit,
  helperRunIsStable,
  restartBackoffDelayMs,
  shouldCircuitBreak,
} from './helper/restart.ts';
export { HelperProcess, helperSpawnEnv } from './helper/child.ts';
