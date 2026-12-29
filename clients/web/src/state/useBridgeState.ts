// Bridge 插件桥接服务连接态、强制更新状态、已安装插件、音源、平台登录态与登录用户云端歌单状态 Hook。

import { useCallback, useEffect, useRef, useState } from 'react';
import type { CustomLxSourceRecord, InstalledPluginRecord, Playlist, PluginForceUpdateStatus } from '@coda-omni/core';
import {
  bridgeApi,
  type ActiveSourceSummary,
  type BridgeHealth,
  type PlatformAuthSummaryItem,
} from '../services/bridgeApi';

export function useBridgeState() {
  const [bridgeOnline, setBridgeOnline] = useState(false);
  const [bridgeHealth, setBridgeHealth] = useState<BridgeHealth | null>(null);
  const [plugins, setPlugins] = useState<InstalledPluginRecord[]>([]);
  const [activeSources, setActiveSources] = useState<ActiveSourceSummary[]>([]);
  const [lxSources, setLxSources] = useState<CustomLxSourceRecord[]>([]);
  const [pluginRepos, setPluginRepos] = useState<string[]>([]);
  const [authPlatforms, setAuthPlatforms] = useState<PlatformAuthSummaryItem[]>([]);
  const [cloudPlaylists, setCloudPlaylists] = useState<Playlist[]>([]);
  const [pluginUpdateStatus, setPluginUpdateStatus] = useState<PluginForceUpdateStatus | null>(null);
  const lastSyncedUpdateRevRef = useRef(0);

  const syncCloudPlaylists = useCallback(async (platforms: PlatformAuthSummaryItem[]) => {
    const loggedInWithLib = platforms.filter((item) => item.auth.loggedIn && item.auth.hasLibrary);
    if (loggedInWithLib.length === 0) {
      setCloudPlaylists([]);
      return;
    }
    const collected: Playlist[] = [];
    await Promise.all(
      loggedInWithLib.map(async (item) => {
        try {
          const lib = await bridgeApi.fetchSourceLibrary(item.source.id);
          for (const pl of lib.playlists ?? []) {
            const raw = pl as Playlist & { name?: string };
            collected.push({
              ...pl,
              title: raw.title || raw.name || '未命名歌单',
              sourceId: pl.sourceId || item.source.id,
            });
          }
        } catch {
          // 忽略单个平台云端歌单拉取异常
        }
      })
    );
    setCloudPlaylists(collected);
  }, []);

  const refreshAuthSummary = useCallback(async () => {
    try {
      const authRes = await bridgeApi.getAuthSummary();
      const list = authRes.platforms ?? [];
      setAuthPlatforms(list);
      await syncCloudPlaylists(list);
    } catch {
      setAuthPlatforms([]);
      setCloudPlaylists([]);
    }
  }, [syncCloudPlaylists]);

  const refreshBridgeState = useCallback(async () => {
    try {
      const health = await bridgeApi.getHealth();
      setBridgeOnline(true);
      setBridgeHealth(health);
      const [plugRes, srcRes, lxRes, repoRes, authRes] = await Promise.all([
        bridgeApi.listPlugins(),
        bridgeApi.listSources(),
        bridgeApi.listLxSources(),
        bridgeApi.listPluginRepos(),
        bridgeApi.getAuthSummary().catch(() => ({ platforms: [] })),
      ]);
      setPlugins(Array.isArray(plugRes?.plugins) ? plugRes.plugins : []);
      setActiveSources(Array.isArray(srcRes?.sources) ? srcRes.sources : []);
      setLxSources(Array.isArray(lxRes?.sources) ? lxRes.sources : []);
      setPluginRepos(Array.isArray(repoRes?.repos) ? repoRes.repos : []);
      const list = authRes.platforms ?? [];
      setAuthPlatforms(list);
      void syncCloudPlaylists(list);
    } catch {
      setBridgeOnline(false);
      setBridgeHealth(null);
      setAuthPlatforms([]);
      setCloudPlaylists([]);
    }
  }, [syncCloudPlaylists]);

  const retryForcePluginUpdate = useCallback(async () => {
    if (!bridgeOnline) return;
    setPluginUpdateStatus((prev) => ({
      state: 'updating',
      blocking: true,
      revision: (prev?.revision ?? 0) + 1,
      message: '正在更新必要插件…',
      total: prev?.total ?? 1,
      completed: 0,
      failedCount: 0,
      inFlightIds: prev?.inFlightIds ?? [],
      updatedIds: [],
      items: prev?.items ?? [],
    }));
    try {
      const next = await bridgeApi.triggerForcePluginUpdate(undefined, true);
      setPluginUpdateStatus(next);
      if (next.state !== 'failed') {
        await refreshBridgeState();
      }
    } catch (err) {
      setPluginUpdateStatus((prev) => ({
        state: 'failed',
        blocking: true,
        revision: (prev?.revision ?? 0) + 1,
        message: `插件更新失败，请重试（${err instanceof Error ? err.message : String(err)}）`,
        total: prev?.total ?? 1,
        completed: 0,
        failedCount: 1,
        inFlightIds: [],
        updatedIds: [],
        items: prev?.items ?? [],
      }));
    }
  }, [bridgeOnline, refreshBridgeState]);

  useEffect(() => {
    void refreshBridgeState();
  }, [refreshBridgeState]);

  useEffect(() => {
    if (!bridgeOnline) return;
    const handleStatus = (next: PluginForceUpdateStatus) => {
      setPluginUpdateStatus(next);
      if (
        next.state === 'up_to_date' &&
        next.updatedIds.length > 0 &&
        next.revision > lastSyncedUpdateRevRef.current
      ) {
        lastSyncedUpdateRevRef.current = next.revision;
        void refreshBridgeState();
      }
    };
    void bridgeApi.getPluginUpdateStatus().then(handleStatus).catch(() => {});
    const unsubscribe = bridgeApi.subscribePluginUpdateEvents(handleStatus);
    return unsubscribe;
  }, [bridgeOnline, refreshBridgeState]);

  return {
    bridgeOnline,
    bridgeHealth,
    plugins,
    activeSources,
    lxSources,
    pluginRepos,
    authPlatforms,
    cloudPlaylists,
    pluginUpdateStatus,
    retryForcePluginUpdate,
    refreshBridgeState,
    refreshAuthSummary,
  };
}
