// Node Bridge 插件停机协调器：维护单例停机 Promise、底层在途 Promise 追踪、实例作废信号、清理失败保留态与故障隔离守卫。

import { SourceError } from '@coda-omni/core';

/** 会话操作在实际调用前复核，并跟踪超时后仍在执行的插件任务。 */
export interface InvocationGuard {
  check(): void;
  track(call: Promise<unknown>): void;
  settled?(result: unknown): void;
}

export class PluginShutdownCoordinator {
  private readonly disposers = new Map<string, () => void>();
  private readonly cleanupFns = new Map<string, () => unknown>();
  private readonly inFlightCalls = new Map<string, Set<Promise<unknown>>>();
  private readonly shutdownPromises = new Map<string, Promise<void>>();
  private readonly failedShutdowns = new Map<string, string>();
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

  /** 仅在明确人工/恢复操作确认后清除停机失败阻塞态，常规重试不得自动清除。 */
  public clearFailedShutdown(pluginId: string): void {
    this.failedShutdowns.delete(pluginId);
  }

  public getBlockingReason(pluginId: string): string | null {
    if (this.quarantined.has(pluginId)) {
      const q = this.quarantined.get(pluginId)?.trim() || '未知故障原因';
      return `插件处于故障隔离保护态，禁止进入新任务: ${q}`;
    }
    if (this.failedShutdowns.has(pluginId)) {
      const failed = this.failedShutdowns.get(pluginId)?.trim() || '未知清理异常';
      return `旧插件实例清理已失败，明确恢复前禁止进入新任务或替换目录: ${failed}`;
    }
    if (this.shutdownPromises.has(pluginId)) return '插件正在停机排空中，暂禁止进入新任务或重启';
    return null;
  }

  public ensureCanStart(pluginId: string): void {
    const reason = this.getBlockingReason(pluginId);
    if (reason) throw new Error(reason);
  }

  /** 追踪底层真实 Promise 直至其真正 settled；调用超时仅拒掉调用方等待，绝不提前移出在途追踪集合。 */
  public trackCall<T>(
    pluginId: string,
    run: () => unknown,
    timeoutMs: number,
    timeoutError: () => Error,
    guard?: InvocationGuard
  ): Promise<T> {
    const blocked = this.getBlockingReason(pluginId);
    if (blocked) return Promise.reject(new SourceError('reloading', blocked));
    let set = this.inFlightCalls.get(pluginId);
    if (!set) {
      set = new Set();
      this.inFlightCalls.set(pluginId, set);
    }
    const call = Promise.resolve().then(() => {
      guard?.check();
      return run() as T;
    });
    // 把回执核验放在限时等待之前。即使请求先超时，最终结果仍会在释放来源队列前处理一次。
    const settled = guard?.settled;
    const underlying = settled ? call.then(
      (value) => { settled(value); return value; },
      (error) => { settled(error); throw error; }
    ) : call;
    guard?.track(underlying);
    set.add(underlying);
    const release = () => {
      const cur = this.inFlightCalls.get(pluginId);
      if (cur) {
        cur.delete(underlying);
        if (cur.size === 0) this.inFlightCalls.delete(pluginId);
      }
    };
    underlying.then(release, release);
    underlying.catch(() => undefined);

    let timer: NodeJS.Timeout | undefined;
    return Promise.race([
      underlying,
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(timeoutError()), timeoutMs);
        timer.unref();
      }),
    ]).finally(() => {
      if (timer) clearTimeout(timer);
    });
  }

  /** 启动或加入该插件的唯一停机 Promise：cleanup 拒绝后持久保留失败态，绝不在下次重试误返成功。 */
  public beginOrJoinShutdown(pluginId: string, onBegin: () => void): Promise<void> {
    const existing = this.shutdownPromises.get(pluginId);
    if (existing) {
      onBegin();
      return existing;
    }

    if (this.failedShutdowns.has(pluginId)) {
      const prevFailed = this.failedShutdowns.get(pluginId)?.trim() || '未知清理异常';
      onBegin();
      return Promise.reject(new Error(`旧插件实例清理已失败，明确恢复前禁止替换目录: ${prevFailed}`));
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
        const rawMsg =
          cleanupOutcome.reason instanceof Error
            ? cleanupOutcome.reason.message
            : String(cleanupOutcome.reason ?? '');
        const msg = rawMsg.trim() || '未知清理异常';
        this.failedShutdowns.set(pluginId, msg);
        throw cleanupOutcome.reason instanceof Error && cleanupOutcome.reason.message.trim()
          ? cleanupOutcome.reason
          : new Error(msg);
      }
    };

    const raw = runShutdown();
    const tracked = raw.then(
      () => {
        if (this.shutdownPromises.get(pluginId) === tracked) {
          this.shutdownPromises.delete(pluginId);
        }
      },
      (err) => {
        const rawMsg = err instanceof Error ? err.message : String(err ?? '');
        const msg = rawMsg.trim() || '未知清理异常';
        this.failedShutdowns.set(pluginId, msg);
        if (this.shutdownPromises.get(pluginId) === tracked) {
          this.shutdownPromises.delete(pluginId);
        }
        throw err instanceof Error && err.message.trim() ? err : new Error(msg);
      }
    );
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
