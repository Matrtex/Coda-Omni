// 按来源串行修改共享插件会话，评论只允许使用当前实例已确认的账号。
import fs from 'node:fs';
import path from 'node:path';
import { isDeepStrictEqual } from 'node:util';
import type { PostCommentRequest } from '@coda-omni/core';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import type { InvocationGuard } from '../runtime/pluginShutdown.js';
import type { RegisteredSourceRuntime } from '../runtime/sandboxBuilder.js';

interface SavedSession {
  pluginId?: string;
  credentials: Record<string, string>;
  profile?: unknown;
  membership?: unknown;
  updatedAt: number;
}

export class SessionConflict extends Error {}
export class LoginRequired extends Error {}

// 仅消费明确的会话信号，网络异常、资料为空和普通业务失败不表示撤权。
export function sessionSignal(value: unknown): 'account_changed' | 'login_required' | undefined {
  const result = value as Record<string, unknown> | null;
  const fields = [result?.code, result?.reason, result?.status, result?.statusCode, result?.message, value];
  if (fields.includes('account_changed')) return 'account_changed';
  if (result?.loggedIn === false || result?.revoked === true || fields.some((field) =>
    field === 401 || field === '401' || field === 'login_required' || field === 'session_revoked' ||
    field === 'session_expired' || field === 'invalid_session' || field === 'unauthorized'
  )) return 'login_required';
}

// 资料能力可选。无论插件返回错误对象还是拒绝 Promise，都不能把明确失效当成资料暂缺。
export async function readProfileField(request: Promise<unknown>) {
  const value = await request.catch((error) => {
    if (error instanceof LoginRequired || error instanceof SessionConflict) throw error;
    return sessionSignal(error) ? error : null;
  });
  const signal = sessionSignal(value);
  if (signal === 'account_changed') throw new SessionConflict();
  if (signal === 'login_required') throw new LoginRequired();
  return value;
}

export function rejectedLogin(value: unknown): boolean {
  const result = value as { ok?: boolean; loggedIn?: boolean; success?: boolean; error?: unknown } | null;
  return value === false || value === null || sessionSignal(value) !== undefined || result?.ok === false ||
    result?.loggedIn === false || result?.success === false || Boolean(result?.error);
}

class SourceQueue {
  // 登录入队只淘汰旧草稿。只有实际提交或重新确认了账号才更替已提交版本。
  draftVersion = 0;
  committedVersion = 0;
  changing = 0;
  private tail = Promise.resolve();
  private running = false;
  private timedOut = false;

  assertAvailable() {
    if (this.timedOut) throw new SessionConflict();
  }

  // 超时只会结束 HTTP 等待。底层任务若未结束，后续调用必须拒绝进入同一实例。
  assertIdle() {
    if (this.running) throw new SessionConflict();
  }

  enqueue<T>(check: () => void, task: (guard: InvocationGuard) => Promise<T>): Promise<T> {
    const result = this.tail.then(() => {
      this.assertIdle();
      check();
      return task({
        check,
        track: (call) => {
          this.running = true;
          const done = () => { this.running = false; this.timedOut = false; };
          call.then(done, done);
        },
      });
    });
    // 调用方已退出但插件尚未结束时，拒绝新登录，不让被拒绝的请求推进会话代次。
    const finish = () => { this.timedOut = this.running; };
    this.tail = result.then(finish, finish);
    return result;
  }
}

interface SessionChange {
  auth: Record<string, unknown>;
  invoke(method: string, ...args: unknown[]): Promise<unknown>;
  invalidate(): void;
  commit(credentials: Record<string, string>, profile: unknown, membership: unknown): void;
  remove(): void;
}

export class NodeAuthSessionStore {
  // 即使主表和退出记录同时不可写，同进程重建存储时也不能直接信任旧文件。
  private static readonly pending = new Map<string, Set<string>>();
  private readonly filePath: string;
  private readonly pendingPath: string;
  private sessions: Record<string, SavedSession> = Object.create(null);
  private readonly queues = new Map<string, SourceQueue>();
  private readonly confirmed = new WeakMap<RegisteredSourceRuntime, SavedSession>();

  constructor(dataDir: string, private readonly manager: PluginHostManager) {
    this.filePath = path.resolve(dataDir, 'auth-sessions.json');
    this.pendingPath = path.resolve(dataDir, 'auth-pending-logouts.json');
    try {
      if (fs.existsSync(this.pendingPath)) {
        const ids: unknown = JSON.parse(fs.readFileSync(this.pendingPath, 'utf8'));
        if (!Array.isArray(ids) || !ids.every((id) => typeof id === 'string')) return;
        const pending = new Set([...this.pendingIds(), ...ids]);
        NodeAuthSessionStore.pending.set(this.filePath, pending);
      }
      if (fs.existsSync(this.filePath)) {
        Object.assign(this.sessions, JSON.parse(fs.readFileSync(this.filePath, 'utf8')));
      }
      for (const id of this.pendingIds()) delete this.sessions[id];
    } catch {
      // 退出记录或主表无法核实时，禁止直接恢复旧会话。
      this.sessions = Object.create(null);
    }
  }

  private pendingIds(): ReadonlySet<string> {
    return NodeAuthSessionStore.pending.get(this.filePath) ?? new Set();
  }

  private persist(sessions = this.sessions, committing?: string): void {
    try {
      const pending = this.pendingIds();
      // 新登录必须先成功写入全表，方可解除对应来源的恢复限制。
      for (const id of pending) {
        if (id !== committing) delete sessions[id];
      }
      fs.writeFileSync(this.filePath, JSON.stringify(sessions, null, 2), 'utf8');
      if (pending.size) {
        fs.rmSync(this.pendingPath, { force: true });
        NodeAuthSessionStore.pending.delete(this.filePath);
      }
    } catch {
      throw new SessionConflict();
    }
  }

  private discard(id: string, rt: RegisteredSourceRuntime) {
    this.confirmed.delete(rt);
    delete this.sessions[id];
    try {
      this.persist();
    } catch {
      const pending = new Set(this.pendingIds()).add(id);
      NodeAuthSessionStore.pending.set(this.filePath, pending);
      try {
        // 只记录来源，绝不复制失效凭据。
        fs.writeFileSync(this.pendingPath, JSON.stringify([...pending]), 'utf8');
      } catch {
        // 存储整体不可写时保留进程内标记，后续写入成功后再清理。
      }
    }
  }

  private queue(id: string): SourceQueue {
    let queue = this.queues.get(id);
    if (!queue) {
      queue = new SourceQueue();
      this.queues.set(id, queue);
    }
    return queue;
  }

  get(id: string): SavedSession | undefined {
    const rt = this.manager.getSourceRuntime(id);
    const saved = this.sessions[id];
    return rt && !this.pendingIds().has(id) && this.confirmed.get(rt) === saved ? saved : undefined;
  }

  private checkSettlement(id: string, saved: SavedSession | undefined, reauth = false) {
    const rt = this.manager.getSourceRuntime(id);
    const queue = this.queue(id);
    const { draftVersion, committedVersion } = queue;
    return (result: unknown) => {
      if (sessionSignal(result) !== 'login_required') return;
      if (!rt || !saved || committedVersion !== queue.committedVersion ||
          rt !== this.manager.getSourceRuntime(id) || saved !== this.sessions[id] ||
          (!reauth && saved !== this.confirmed.get(rt))) throw new SessionConflict();
      const switching = draftVersion !== queue.draftVersion;
      this.discard(id, rt);
      queue.draftVersion++;
      // 排队中的切号仍向旧评论返回冲突，但不得吞掉原账号的真实撤权。
      if (switching && !reauth) throw new SessionConflict();
      throw new LoginRequired();
    };
  }

  async refreshProfile(id: string, saved: SavedSession) {
    const queue = this.queue(id);
    const check = () => {
      if (queue.changing || this.get(id) !== saved) throw new SessionConflict();
    };
    const settled = this.checkSettlement(id, saved);
    // 旧的资料请求不能把已被替换的账号写回缓存，也不能将旧凭据交给新实例。
    await queue.enqueue(check, async (guard) => {
      const read = async (method: string) => {
        check();
        queue.assertIdle();
        return readProfileField(
          this.manager.invokeCapability(id, 'auth@1', method, [{ ...saved.credentials }], undefined, { ...guard, settled })
        );
      };
      const profile = await read('getProfile');
      const membership = await read('getMembership');
      check();
      if (profile || membership) {
        Object.assign(saved, { profile, membership, updatedAt: Date.now() });
        this.persist();
      }
    }).catch(() => undefined);
  }

  async change<T>(id: string, task: (session: SessionChange) => Promise<T>): Promise<T> {
    const rt = this.manager.getSourceRuntime(id);
    if (!rt) throw new SessionConflict();
    const queue = this.queue(id);
    const check = () => {
      if (this.manager.getSourceRuntime(id) !== rt) throw new SessionConflict();
    };
    queue.assertAvailable();
    // 入队即废弃旧草稿，避免排队期间的登录请求把评论带到另一个账号。
    queue.draftVersion++;
    queue.changing++;
    try {
      return await queue.enqueue(check, async (guard) => {
        const ready = () => {
          check();
          queue.assertIdle();
        };
        const result = await task({
          auth: rt.capabilities['auth@1'] ?? {},
          invoke: async (method, ...args) => {
            ready();
            // 切号前已撤下旧绑定。仅当这次核验使用完全相同的凭据时才可删除旧记录。
            const saved = this.sessions[id];
            const same = saved && (!saved.pluginId || saved.pluginId === rt.pluginId) &&
              ['validate', 'restoreSession', 'getProfile', 'getMembership'].includes(method) &&
              isDeepStrictEqual(args[0], saved.credentials);
            const authGuard = same ? { ...guard, settled: this.checkSettlement(id, saved, true) } : guard;
            return this.manager.invokeCapability(id, 'auth@1', method, args, undefined, authGuard);
          },
          invalidate: () => this.confirmed.delete(rt),
          commit: (credentials, profile, membership) => {
            ready();
            const saved = { pluginId: rt.pluginId, credentials: { ...credentials }, profile, membership, updatedAt: Date.now() };
            // 落盘失败时插件可能已经切号，旧绑定和未提交的新绑定都不能用于写入。
            this.confirmed.delete(rt);
            this.persist({ ...this.sessions, [id]: saved }, id);
            queue.committedVersion++;
            this.sessions[id] = saved;
            this.confirmed.set(rt, saved);
          },
          remove: () => this.discard(id, rt),
        });
        ready();
        return result;
      });
    } finally {
      queue.changing--;
    }
  }

  async restoreAll() {
    for (const id of Object.keys(this.sessions)) {
      const rt = this.manager.getSourceRuntime(id);
      if (!rt || this.get(id) || this.pendingIds().has(id)) continue;
      await this.change(id, async (session) => {
        const saved = this.sessions[id];
        if (!saved || this.get(id) || this.pendingIds().has(id) || (saved.pluginId && saved.pluginId !== rt.pluginId)) return;
        const result = await session.invoke('restoreSession', { ...saved.credentials });
        if (!rejectedLogin(result) && this.manager.getSourceRuntime(id) === rt && this.sessions[id] === saved) {
          this.queue(id).committedVersion++;
          this.confirmed.set(rt, saved);
        }
      }).catch(() => undefined);
    }
  }

  // 先固定收件时的账号，再读取请求体。实际执行插件函数的微任务中再复核一次。
  prepareComment(id: string) {
    const capability = this.manager.commentWriter(id);
    if (!capability) return undefined;
    const rt = this.manager.getSourceRuntime(id);
    const queue = this.queue(id);
    const { draftVersion, changing } = queue;
    const saved = this.get(id);
    const settled = this.checkSettlement(id, saved);
    const check = () => {
      if (changing || queue.changing || draftVersion !== queue.draftVersion ||
          rt !== this.manager.getSourceRuntime(id) || capability !== this.manager.commentWriter(id) ||
          saved !== this.get(id)) throw new SessionConflict();
      if (!saved || !Object.keys(saved.credentials).length) throw new LoginRequired();
    };
    return async (input: PostCommentRequest) => {
      check();
      return queue.enqueue(check, (guard) =>
        this.manager.invokeCapability(id, capability, 'postComment', [input], 10000, { ...guard, settled })
      );
    };
  }
}
