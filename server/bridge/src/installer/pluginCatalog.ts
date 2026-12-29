// 插件目录源解析、SHA-256 格式校验与受信任镜像地址派生辅助函数。

import { URL } from 'node:url';
import type { PluginRepoFeed } from '@coda-omni/core';

const JSDELIVR_MIRROR_HOSTS = ['cdn.jsdelivr.net', 'fastly.jsdelivr.net', 'gcore.jsdelivr.net'] as const;

export function isValidSha256Hex(raw?: string): boolean {
  return typeof raw === 'string' && /^[0-9a-f]{64}$/i.test(raw.trim());
}

/** 推导受信任多节点镜像备用地址，严禁对含查询参数、凭据或片段的地址派生第三方镜像。 */
export function deriveFallbackDownloadUrls(rawUrl: string): string[] {
  try {
    const u = new URL(rawUrl.trim());
    if (u.protocol !== 'https:' || u.username || u.password || u.search || u.hash || u.port) return [];
    const host = u.hostname.replace(/\.+$/, '').toLowerCase();
    const m = (JSDELIVR_MIRROR_HOSTS as readonly string[]).includes(host)
      ? /^\/gh\/([^/]+)\/([^/@]+)@([^/]+)\/(.+)$/.exec(u.pathname)
      : host === 'raw.githubusercontent.com'
        ? /^\/([^/]+)\/([^/]+)\/([^/]+)\/(.+)$/.exec(u.pathname)
        : null;
    if (!m) return [];
    const [, owner, repo, ref, pathInRepo] = m as unknown as [string, string, string, string, string];
    if (!owner || !repo || !ref || !pathInRepo || pathInRepo.split('/').some((s) => !s || s === '..')) return [];
    const out = JSDELIVR_MIRROR_HOSTS.map((h) => `https://${h}/gh/${owner}/${repo}@${ref}/${pathInRepo}`).filter(
      (c) => c !== u.toString()
    );
    const rawC = `https://raw.githubusercontent.com/${owner}/${repo}/${ref}/${pathInRepo}`;
    if (rawC !== u.toString()) out.push(rawC);
    return out;
  } catch {
    return [];
  }
}

export function parsePluginRepoFeed(
  url: string,
  data: { name?: string; plugins?: Array<Record<string, unknown>> },
  isAllowedUrl: (u: string) => boolean
): PluginRepoFeed {
  const base = new URL(url);
  if (!data || typeof data !== 'object' || !Array.isArray(data.plugins) || data.plugins.length === 0) {
    throw new Error('插件目录缺少有效的非空 plugins 列表');
  }
  const plugins = data.plugins.map((item) => {
    if (!item || typeof item !== 'object') throw new Error('插件目录条目无效');
    const next = { ...item };
    const id = String(item.id || '').trim();
    if (!id || id === '.' || id === '..' || !/^[a-zA-Z0-9._-]{1,64}$/.test(id)) {
      throw new Error('插件目录包含非法插件 ID，已拒绝加载');
    }
    const rawUrl = String(item.url || item.downloadUrl || '').trim();
    if (!rawUrl) throw new Error(`插件 ${id} 缺少下载地址，已拒绝加载`);
    const absUrl = new URL(rawUrl, base).toString();
    if (!isAllowedUrl(absUrl)) throw new Error(`插件 ${id} 下载地址不受信任，已拒绝加载`);
    next.url = absUrl;
    if (item.sha256 !== undefined && item.sha256 !== null && !isValidSha256Hex(String(item.sha256))) {
      throw new Error(`插件 ${id} 的 SHA-256 摘要格式无效，已拒绝加载`);
    }
    const rawIcon = String(item.iconUrl || '').trim();
    if (rawIcon) {
      try {
        const absIcon = new URL(rawIcon, base).toString();
        if (isAllowedUrl(absIcon)) next.iconUrl = absIcon;
        else delete next.iconUrl;
      } catch {
        delete next.iconUrl;
      }
    }
    return next;
  });
  return {
    name: data.name || base.hostname,
    url,
    plugins: plugins as unknown as PluginRepoFeed['plugins'],
    fetchedAt: Date.now(),
  };
}
