// Bridge 插件桥接服务连接态、已安装插件、音源与自定义脚本列表状态 Hook。

import { useCallback, useEffect, useState } from 'react';
import type { CustomLxSourceRecord, InstalledPluginRecord } from '@coda-omni/core';
import { bridgeApi, type ActiveSourceSummary, type BridgeHealth } from '../services/bridgeApi';

export function useBridgeState() {
  const [bridgeOnline, setBridgeOnline] = useState(false);
  const [bridgeHealth, setBridgeHealth] = useState<BridgeHealth | null>(null);
  const [plugins, setPlugins] = useState<InstalledPluginRecord[]>([]);
  const [activeSources, setActiveSources] = useState<ActiveSourceSummary[]>([]);
  const [lxSources, setLxSources] = useState<CustomLxSourceRecord[]>([]);
  const [pluginRepos, setPluginRepos] = useState<string[]>([]);

  const refreshBridgeState = useCallback(async () => {
    try {
      const health = await bridgeApi.getHealth();
      setBridgeOnline(true);
      setBridgeHealth(health);
      const [plugRes, srcRes, lxRes, repoRes] = await Promise.all([
        bridgeApi.listPlugins(),
        bridgeApi.listSources(),
        bridgeApi.listLxSources(),
        bridgeApi.listPluginRepos(),
      ]);
      setPlugins(plugRes.plugins);
      setActiveSources(srcRes.sources);
      setLxSources(lxRes.sources);
      setPluginRepos(repoRes.repos);
    } catch {
      setBridgeOnline(false);
      setBridgeHealth(null);
    }
  }, []);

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
    refreshBridgeState,
  };
}
