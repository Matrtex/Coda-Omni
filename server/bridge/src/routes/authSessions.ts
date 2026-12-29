// 按来源串行修改共享插件会话，评论只允许使用当前实例已确认的账号。
import fs from 'node:fs';
import path from 'node:path';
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
  generation = 0;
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
  private readonly filePath: string;
  private sessions: Record<string, SavedSession> = Object.create(null);
  private readonly queues = new Map<string, SourceQueue>();
  private readonly confirmed = new WeakMap<RegisteredSourceRuntime, SavedSession>();

  constructor(dataDir: string, private readonly manager: PluginHostManager) {
    this.filePath = path.join(dataDir, 'auth-sessions.json');
    try {
      if (fs.existsSync(this.filePath)) {
        Object.assign(this.sessions, JSON.parse(fs.readFileSync(this.filePath, 'utf-8')));
      }
    } catch {
      // 损坏的缓存不作为登录依据。
    }
  }

  private persist(sessions = this.sessions): void {
    try {
      fs.writeFileSync(this.filePath, JSON.stringify(sessions, null, 2), 'utf-8');
    } catch {
      throw new SessionConflict();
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
    return rt && this.confirmed.get(rt) === saved ? saved : undefined;
  }

  private checkSettlement(id: string, saved: SavedSession | undefined) {
    const rt = this.manager.getSourceRuntime(id);
    const queue = this.queue(id);
    const generation = queue.generation;
    return (result: unknown) => {
      if (sessionSignal(result) !== 'login_required') return;
      if (!rt || !saved || generation !== queue.generation ||
          rt !== this.manager.getSourceRuntime(id) || saved !== this.get(id)) throw new SessionConflict();
      this.confirmed.delete(rt);
      queue.generation++;
      delete this.sessions[id];
      this.persist();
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
    queue.generation++;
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
            return this.manager.invokeCapability(id, 'auth@1', method, args, undefined, guard);
          },
          invalidate: () => this.confirmed.delete(rt),
          commit: (credentials, profile, membership) => {
            ready();
            const saved = { pluginId: rt.pluginId, credentials: { ...credentials }, profile, membership, updatedAt: Date.now() };
            // 落盘失败时插件可能已经切号，旧绑定和未提交的新绑定都不能用于写入。
            this.confirmed.delete(rt);
            this.persist({ ...this.sessions, [id]: saved });
            this.sessions[id] = saved;
            this.confirmed.set(rt, saved);
          },
          remove: () => {
            this.confirmed.delete(rt);
            delete this.sessions[id];
            this.persist();
          },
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
      if (!rt || this.get(id)) continue;
      await this.change(id, async (session) => {
        const saved = this.sessions[id];
        if (!saved || this.get(id) || (saved.pluginId && saved.pluginId !== rt.pluginId)) return;
        const result = await session.invoke('restoreSession', { ...saved.credentials });
        if (!rejectedLogin(result) && this.manager.getSourceRuntime(id) === rt && this.sessions[id] === saved) {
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
    const { generation, changing } = queue;
    const saved = this.get(id);
    const settled = this.checkSettlement(id, saved);
    const check = () => {
      if (changing || queue.changing || generation !== queue.generation ||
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
