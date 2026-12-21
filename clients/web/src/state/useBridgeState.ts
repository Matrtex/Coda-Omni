// Bridge 插件桥接服务连接态、已安装插件、音源、平台登录态与登录用户云端歌单状态 Hook。

import { useCallback, useEffect, useState } from 'react';
import type { CustomLxSourceRecord, InstalledPluginRecord, Playlist } from '@coda-omni/core';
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

  useEffect(() => {
    void refreshBridgeState();
  }, [refreshBridgeState]);

  return {
    bridgeOnline,
    bridgeHealth,
    plugins,
    activeSources,
    lxSources,
    pluginRepos,
    authPlatforms,
    cloudPlaylists,
    refreshBridgeState,
    refreshAuthSummary,
  };
}
