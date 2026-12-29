// Node Bridge 插件停机协调器：维护单例停机 Promise、在途调用追踪、实例作废信号与故障隔离守卫，杜绝重复 cleanup 与旧回调写状态。

import { SourceError } from '@coda-omni/core';

export class PluginShutdownCoordinator {
  private readonly disposers = new Map<string, () => void>();
  private readonly cleanupFns = new Map<string, () => unknown>();
  private readonly inFlightCalls = new Map<string, Set<Promise<unknown>>>();
  private readonly shutdownPromises = new Map<string, Promise<void>>();
  private readonly quarantined = new Map<string, string>();

  public registerInstance(pluginId: string, dispose: () => void, cleanup?: () => unknown): void {
    this.disposers.set(pluginId, dispose);
    if (cleanup) this.cleanupFns.set(pluginId, cleanup);
    else this.cleanupFns.delete(pluginId);
  }

  public quarantine(pluginId: string, reason: string): void {
    this.quarantined.set(pluginId, reason);
  }

  public clearQuarantine(pluginId: string): void {
    this.quarantined.delete(pluginId);
  }

  public getBlockingReason(pluginId: string): string | null {
    const q = this.quarantined.get(pluginId);
    if (q) return `插件处于故障隔离保护态，禁止进入新任务: ${q}`;
    if (this.shutdownPromises.has(pluginId)) return '插件正在停机排空中，暂禁止进入新任务或重启';
    return null;
  }

  public ensureCanStart(pluginId: string): void {
    const reason = this.getBlockingReason(pluginId);
    if (reason) throw new Error(reason);
  }

  public trackCall<T>(pluginId: string, run: () => Promise<T>): Promise<T> {
    const blocked = this.getBlockingReason(pluginId);
    if (blocked) return Promise.reject(new SourceError('reloading', blocked));
    let set = this.inFlightCalls.get(pluginId);
    if (!set) {
      set = new Set();
      this.inFlightCalls.set(pluginId, set);
    }
    const task = run();
    set.add(task);
    const cleanup = () => {
      const cur = this.inFlightCalls.get(pluginId);
      if (cur) {
        cur.delete(task);
        if (cur.size === 0) this.inFlightCalls.delete(pluginId);
      }
    };
    task.then(cleanup, cleanup);
    return task;
  }

  /** 启动或加入该插件的唯一停机 Promise：切断新入口、作废旧实例防状态写入、排空在途任务并至多执行一次 cleanup。 */
  public beginOrJoinShutdown(pluginId: string, onBegin: () => void): Promise<void> {
    const existing = this.shutdownPromises.get(pluginId);
    if (existing) {
      onBegin();
      return existing;
    }

    onBegin();
    const dispose = this.disposers.get(pluginId);
    this.disposers.delete(pluginId);
    if (dispose) {
      try {
        dispose();
      } catch {
        // 忽略作废回调内部异常
      }
    }

    const cleanup = this.cleanupFns.get(pluginId);
    this.cleanupFns.delete(pluginId);
    const inFlightSnapshot = Array.from(this.inFlightCalls.get(pluginId) ?? []);

    if (!cleanup && inFlightSnapshot.length === 0) {
      return Promise.resolve();
    }

    const runShutdown = async (): Promise<void> => {
      const cleanupProm = cleanup ? Promise.resolve().then(() => cleanup()) : Promise.resolve();
      const [, cleanupOutcome] = await Promise.allSettled([
        Promise.allSettled(inFlightSnapshot),
        cleanupProm,
      ]);
      if (cleanupOutcome.status === 'rejected') {
        throw cleanupOutcome.reason;
      }
    };

    const raw = runShutdown();
    const tracked = raw.finally(() => {
      if (this.shutdownPromises.get(pluginId) === tracked) {
        this.shutdownPromises.delete(pluginId);
      }
    });
    // 挂接空 catch 避免首次调用超时返回后，后台仍在运行的停机 Promise 最终拒绝导致未处理异常。
    tracked.catch(() => undefined);
    this.shutdownPromises.set(pluginId, tracked);
    return tracked;
  }

  public async waitShutdown(
    pluginId: string,
    timeoutMs: number,
    failOnError: boolean,
    onBegin: () => void,
    onWarn?: (msg: string) => void
  ): Promise<void> {
    const shutdownProm = this.beginOrJoinShutdown(pluginId, onBegin);
    let timer: NodeJS.Timeout | undefined;
    try {
      await Promise.race([
        shutdownProm,
        new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(new Error(`等待旧插件实例与在途任务停机超时（${timeoutMs}ms）`)),
            timeoutMs
          );
          timer.unref();
        }),
      ]);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onWarn?.(`旧插件实例停机未完成: ${msg}`);
      if (failOnError) {
        throw new Error(`插件停机确认失败，已中止操作并保留旧状态: ${msg}`);
      }
    } finally {
      if (timer) clearTimeout(timer);
    }
  }
}
