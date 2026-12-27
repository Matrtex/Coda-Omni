// 仅使用已启用插件声明的跨站播放器来源，曲目数据只能指定受限的相对路径。

import type { PluginManifest } from '@coda-omni/core';

function playerOrigin(raw: unknown, hosts: string[], hostOrigin: string): URL | null {
  if (typeof raw !== 'string' || raw.length > 255 || raw === hostOrigin) return null;
  try {
    const url = new URL(raw);
    if (url.origin !== raw || url.protocol !== 'https:' || url.port || !hosts.includes(url.hostname)) return null;
    if (!/^(?:[a-z0-9-]+\.)+[a-z]{2,}$/.test(url.hostname) || /\.(?:localhost|local)$/.test(url.hostname)) return null;
    return url;
  } catch {
    return null;
  }
}

export function pluginPlayerLinks(manifest: PluginManifest, sourceId: string, path: unknown, hostOrigin: string) {
  if (typeof path !== 'string' || path.length > 512 || !/^(\/[A-Za-z0-9_-]+)+(\?[a-zA-Z]+=\d+)?$/.test(path)) {
    return null;
  }
  if (!Array.isArray(manifest.permissions) || !manifest.permissions.includes('ui.web')) return null;
  if (!Array.isArray(manifest.hosts) || !Array.isArray(manifest.sources)) return null;
  const source = manifest.sources.find((s) => s.id === sourceId);
  const player = source?.profile?.playback?.webPlayer;
  if (!player || !Array.isArray(source.requires) || !source.requires.includes('playback.audio@1')) return null;
  const frame = playerOrigin(player.embedOrigin, manifest.hosts, hostOrigin);
  const site = playerOrigin(player.openOrigin, manifest.hosts, hostOrigin);
  if (!frame || !site) return null;
  return { embed: frame.origin + path, open: site.origin + path, host: frame.host, site: site.host };
}
