// Node Bridge 通用插件强制更新管理器：与 Rust Bridge 保持 100% 一致的状态机、并发去重、fail-closed 校验与 SSE 推送。

import type http from 'node:http';
import {
  evaluatePluginForceUpdate,
  type PluginForceUpdateItem,
  type PluginForceUpdateStatus,
} from '@coda-omni/core';
import { isValidSha256Hex, type PluginHostManager } from '../runtime/pluginHost.js';
import { type NodeAuthSessionStore, restoreNodeSavedSessions } from './authRoutes.js';

export interface CatalogPlatformCandidate {
  id: string;
  name?: string;
  version?: string;
  minVersion?: string;
  required?: boolean;
  forceUpdate?: boolean;
  url: string;
  sha256?: string;
  installed: boolean;
  installedVersion?: string;
  updateAvailable: boolean;
  belowMinVersion?: boolean;
}

export class NodePluginForceUpdater {
  private revision = 0;
  private checking = false;
  private lastCheckedAt?: number;
  private lastUpdatedAt?: number;
  private readonly items = new Map<string, PluginForceUpdateItem>();
  private updatedIds: string[] = [];
  private readonly inFlight = new Map<string, Promise<void>>();
  private readonly listeners = new Set<(status: PluginForceUpdateStatus) => void>();

  public snapshot(): PluginForceUpdateStatus {
    const items = Array.from(this.items.values()).sort((a, b) => a.id.localeCompare(b.id));
    const inFlightIds = items.filter((i) => i.status === 'updating' || i.status === 'pending').map((i) => i.id);
    const failedItems = items.filter((i) => i.status === 'failed');
    const completed = items.filter((i) => i.status === 'updated').length;
    const total = items.length;
    const failedCount = failedItems.length;

    let state: PluginForceUpdateStatus['state'] = 'idle';
    let blocking = false;
    let message = '';

    if (inFlightIds.length > 0) {
      state = 'updating';
      blocking = items.some((i) => (i.status === 'updating' || i.status === 'pending') && (i.forceUpdate || i.required));
      const names = items
        .filter((i) => i.status === 'updating' || i.status === 'pending')
        .map((i) => i.name)
        .slice(0, 2);
      message = names.length
        ? `正在更新必要插件（${completed + 1}/${Math.max(1, total)}）：${names.join('、')}…`
        : '正在更新必要插件…';
    } else if (failedCount > 0) {
      state = 'failed';
      blocking = failedItems.some((i) => i.forceUpdate || i.required);
      const names = failedItems.map((i) => i.name).slice(0, 2);
      const firstErr = failedItems[0]?.error || '';
      message = firstErr
        ? `插件更新失败（${names.join('、')}）：${firstErr}`
        : `插件更新失败（${names.join('、')}），请重试`;
    } else if (this.checking) {
      state = 'checking';
      message = '正在检查必要插件更新…';
    } else if (this.lastCheckedAt !== undefined) {
      state = 'up_to_date';
      message = this.updatedIds.length
        ? `已自动更新 ${this.updatedIds.length} 个插件至最新版本`
        : '所有已安装插件均为最新版本';
    }

    return {
      state,
      blocking,
      revision: this.revision,
      message,
      total,
      completed,
      failedCount,
      inFlightIds,
      updatedIds: [...this.updatedIds],
      lastCheckedAt: this.lastCheckedAt,
      lastUpdatedAt: this.lastUpdatedAt,
      items,
    };
  }

  public subscribe(listener: (status: PluginForceUpdateStatus) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private emit(): PluginForceUpdateStatus {
    this.revision += 1;
    const snap = this.snapshot();
    for (const fn of this.listeners) {
      try {
        fn(snap);
      } catch {
        // 忽略单个监听连接异常
      }
    }
    return snap;
  }

  public triggerFromCatalog(
    platforms: CatalogPlatformCandidate[],
    stale: boolean,
    pluginManager: PluginHostManager,
    authStore: NodeAuthSessionStore
  ): void {
    if (stale || process.env.CODA_DISABLE_AUTO_PLUGIN_UPDATE === '1') return;
    const candidates = platforms.filter((p) => p.installed && (p.forceUpdate || p.updateAvailable || p.belowMinVersion));
    if (candidates.length === 0) {
      const installedIds = new Set(pluginManager.listPlugins().map((p) => p.id));
      this.lastCheckedAt = Date.now();
      for (const [id, item] of this.items.entries()) {
        if (!installedIds.has(id) || (item.status !== 'updating' && item.status !== 'pending')) {
          this.items.delete(id);
        }
      }
      this.emit();
      return;
    }
    this.lastCheckedAt = Date.now();
    for (const c of candidates) {
      const existing = this.items.get(c.id);
      if (existing?.status !== 'updating') {
        this.items.set(c.id, {
          id: c.id,
          name: c.name || c.id,
          currentVersion: c.installedVersion || '',
          targetVersion: c.version || '1.0.0',
          minVersion: c.minVersion,
          required: Boolean(c.required ?? true),
          forceUpdate: true,
          status: 'pending',
          attempts: existing?.attempts ?? 0,
        });
      }
    }
    this.emit();
    void this.runWithCandidates(candidates, pluginManager, authStore);
  }

  public async runWithCandidates(
    candidates: CatalogPlatformCandidate[],
    pluginManager: PluginHostManager,
    authStore: NodeAuthSessionStore
  ): Promise<PluginForceUpdateStatus> {
    this.checking = false;
    this.lastCheckedAt = Date.now();
    const waitList: Promise<void>[] = [];
    const claimed: CatalogPlatformCandidate[] = [];

    for (const cand of candidates) {
      const active = this.inFlight.get(cand.id);
      if (active) {
        waitList.push(active);
        continue;
      }
      claimed.push(cand);
    }

    if (claimed.length > 0) {
      this.updatedIds = [];
      for (const cand of claimed) {
        const prev = this.items.get(cand.id);
        this.items.set(cand.id, {
          id: cand.id,
          name: cand.name || cand.id,
          currentVersion: cand.installedVersion || '',
          targetVersion: cand.version || '1.0.0',
          minVersion: cand.minVersion,
          required: Boolean(cand.required ?? true),
          forceUpdate: true,
          status: 'updating',
          attempts: (prev?.attempts ?? 0) + 1,
        });
      }
      this.emit();

      for (const cand of claimed) {
        const job = (async () => {
          try {
            if (!isValidSha256Hex(cand.sha256)) {
              throw new Error('插件目录条目缺少有效的 64 位 SHA-256 摘要，已拒绝自动覆盖旧版');
            }
            const rec = await pluginManager.installFromUrl(cand.url, cand.sha256, {
              id: cand.id,
              version: cand.version,
              requireInstalled: true,
              preserveMode: true,
            });
            if (rec.mode !== 'disabled' && !rec.active) throw new Error(rec.lastError || '新版本插件未能激活');
            if (rec.mode !== 'disabled') {
              await restoreNodeSavedSessions(pluginManager, authStore);
            }
            const item = this.items.get(cand.id);
            if (item) {
              item.currentVersion = cand.version || item.targetVersion;
              item.status = 'updated';
              delete item.error;
            }
            if (!this.updatedIds.includes(cand.id)) this.updatedIds.push(cand.id);
            this.lastUpdatedAt = Date.now();
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            if (msg.includes('被卸载')) {
              this.items.delete(cand.id);
            } else {
              const item = this.items.get(cand.id);
              if (item) {
                item.status = 'failed';
                item.error = msg;
              }
            }
          } finally {
            this.inFlight.delete(cand.id);
            this.emit();
          }
        })();
        this.inFlight.set(cand.id, job);
        waitList.push(job);
      }
    }

    if (waitList.length > 0) {
      await Promise.allSettled(waitList);
    }
    return this.snapshot();
  }

  public handleSse(req: http.IncomingMessage, res: http.ServerResponse): void {
    res.writeHead(200, {
      'Content-Type': 'text/event-stream; charset=utf-8',
      'Cache-Control': 'no-cache',
      Connection: 'keep-alive',
    });
    const send = (status: PluginForceUpdateStatus) => {
      if (res.writableEnded) return;
      res.write(`event: plugin-update\ndata: ${JSON.stringify(status)}\n\n`);
    };
    send(this.snapshot());
    const unsub = this.subscribe(send);
    const keepalive = setInterval(() => {
      if (!res.writableEnded) res.write(': keepalive\n\n');
    }, 25_000);
    req.on('close', () => {
      clearInterval(keepalive);
      unsub();
    });
  }
}

export function annotatePlatformForceUpdate(
  item: Record<string, unknown>,
  installedVersion: string | undefined,
  stale: boolean
) {
  const minVersion = typeof item.minVersion === 'string' && item.minVersion.trim() ? item.minVersion.trim() : undefined;
  return evaluatePluginForceUpdate(
    {
      version: String(item.version || '1.0.0'),
      minVersion,
      required: Boolean(item.required),
      forceUpdate: Boolean(item.forceUpdate),
    },
    installedVersion,
    stale
  );
}
