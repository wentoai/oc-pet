// @ts-nocheck
/**
 * 桌面侧重启：同一时刻只允许一次「停旧 → 起新」，连续请求排队而非交错。
 *
 * 不自己停拉进程（归 ./spawn），不重算配置（归 ./pets）。
 * @module oc-pet/src/host/plugin/desktop/sync
 */
import type { DesktopHelperDeps } from './types.ts';
import type { DesktopPets } from './pets.ts';
import type { DesktopSpawn } from './spawn.ts';

/** DesktopSync的输入。 */
export type DesktopSyncInput = Pick<DesktopHelperDeps, 'log'> &
  Pick<DesktopPets, 'logDesktopDecision'> &
  Pick<DesktopSpawn, 'startHelper' | 'stopHelperAndWait'>;

/**
 * 创建DesktopSync。
 */
export function createDesktopSync(deps: DesktopSyncInput) {
  const { log, logDesktopDecision, startHelper, stopHelperAndWait } = deps;

  let desktopSyncQueue: Promise<void> = Promise.resolve();

  const restartDesktop = (): Promise<void> => {
    desktopSyncQueue = desktopSyncQueue
      .then(async () => {
        // 判定是现读的（pets 不持有状态），这里只补一行诊断日志。
        logDesktopDecision();
        await stopHelperAndWait('desktop-config-change');
        startHelper();
      })
      .catch((e: unknown) => {
        log.warn(`[oc-pet] 重启桌宠进程失败：${e instanceof Error ? e.message : String(e)}`);
      });
    return desktopSyncQueue;
  };

  return { requestRestart: restartDesktop };
}

/** DesktopSync的产出。 */
export type DesktopSync = ReturnType<typeof createDesktopSync>;
