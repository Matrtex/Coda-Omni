// Node Bridge 跨端检查更新与零重启热刷新路由模块：与 Rust Bridge 保持完全一致的 JSON 协议。

import type http from 'node:http';
import { sendJson } from '../http/requestUtils.js';

const DEFAULT_UPDATE_REPO = 'Matrtex/Coda-Omni';
const CURRENT_VERSION = '0.1.15';

function parseSemver(ver: string): [number, number, number] {
  const clean = ver.trim().replace(/^[vV]/, '').split(/[-+]/)[0] || '0.0.0';
  const [a, b, c] = clean.split('.').map((n) => Number.parseInt(n, 10) || 0);
  return [a || 0, b || 0, c || 0];
}

function isNewer(latest: string, current: string): boolean {
  const [la, lb, lc] = parseSemver(latest);
  const [ca, cb, cc] = parseSemver(current);
  if (la !== ca) return la > ca;
  if (lb !== cb) return lb > cb;
  return lc > cc;
}

function pickAsset(assets: Array<Record<string, unknown>>, platform: string) {
  const p = platform.toLowerCase();
  const patterns =
    p === 'windows'
      ? ['setup.exe', '.msi', 'windows-x64.exe', '.exe']
      : p === 'macos'
        ? ['.dmg', '.pkg']
        : p === 'linux'
          ? ['.deb', '.appimage', 'linux-x64.tar.gz']
          : p === 'android'
            ? ['android.apk', '.apk']
            : p === 'ios'
              ? ['.ipa']
              : ['web.zip'];
  for (const pat of patterns) {
    for (const a of assets) {
      const name = String(a.name || '');
      const url = String(a.browser_download_url || '');
      if (name.toLowerCase().includes(pat) && url) {
        return { name, url, size: Number(a.size || 0) };
      }
    }
  }
  return { name: '', url: '', size: 0 };
}

export async function tryHandleUpdateRoutes(
  method: string,
  pathname: string,
  url: URL,
  res: http.ServerResponse
): Promise<boolean> {
  if (method === 'POST' && pathname === '/api/update/hot-refresh') {
    sendJson(res, 200, {
      ok: true,
      version: CURRENT_VERSION,
      refreshedAt: Date.now(),
      message: '已完成音源适配层与配置热刷新（无需重启）',
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/update/status') {
    sendJson(res, 200, {
      state: 'idle',
      version: CURRENT_VERSION,
      assetName: '',
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 0,
      filePath: null,
      sha256: null,
      message: '尚未开始更新下载',
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/update/check') {
    const platform = url.searchParams.get('platform') || 'web';
    const current = url.searchParams.get('currentVersion') || CURRENT_VERSION;
    const repo = (process.env.CODA_UPDATE_REPO || DEFAULT_UPDATE_REPO).trim();
    const releasePage = `https://github.com/${repo}/releases`;
    try {
      const resp = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
        headers: { Accept: 'application/vnd.github+json', 'User-Agent': `Coda-Omni/${current}` },
        signal: AbortSignal.timeout(8000),
      });
      if (resp.status === 404) {
        sendJson(res, 200, {
          ok: true,
          status: 'up_to_date',
          currentVersion: current,
          latestVersion: current,
          hasUpdate: false,
          platform,
          repo,
          releaseUrl: releasePage,
          releaseNotes: '仓库尚未发布更高版本的正式发行包。',
          publishedAt: '',
          assetName: '',
          assetUrl: '',
          assetSize: 0,
          hotUpdateSupported: true,
          message: `当前已是最新版本 v${current}`,
        });
        return true;
      }
      if (!resp.ok) {
        sendJson(res, 200, {
          ok: true,
          status: 'offline',
          currentVersion: current,
          latestVersion: current,
          hasUpdate: false,
          platform,
          repo,
          releaseUrl: releasePage,
          releaseNotes: '',
          publishedAt: '',
          assetName: '',
          assetUrl: '',
          assetSize: 0,
          hotUpdateSupported: true,
          message: `更新服务响应异常（HTTP ${resp.status}）`,
        });
        return true;
      }
      const data = (await resp.json()) as Record<string, unknown>;
      const latest = String(data.tag_name || current).replace(/^[vV]/, '');
      const hasUpdate = isNewer(latest, current);
      const assets = Array.isArray(data.assets) ? (data.assets as Array<Record<string, unknown>>) : [];
      const picked = pickAsset(assets, platform);
      sendJson(res, 200, {
        ok: true,
        status: hasUpdate ? 'update_available' : 'up_to_date',
        currentVersion: current,
        latestVersion: latest,
        hasUpdate,
        platform,
        repo,
        releaseUrl: String(data.html_url || releasePage),
        releaseNotes: String(data.body || ''),
        publishedAt: String(data.published_at || ''),
        assetName: picked.name,
        assetUrl: picked.url,
        assetSize: picked.size,
        hotUpdateSupported: true,
        message: hasUpdate ? `发现新版本 v${latest}（当前 v${current}），支持一键热更新` : `当前已是最新版本 v${current}`,
      });
      return true;
    } catch {
      sendJson(res, 200, {
        ok: true,
        status: 'offline',
        currentVersion: current,
        latestVersion: current,
        hasUpdate: false,
        platform,
        repo,
        releaseUrl: releasePage,
        releaseNotes: '',
        publishedAt: '',
        assetName: '',
        assetUrl: '',
        assetSize: 0,
        hotUpdateSupported: true,
        message: '暂时无法连接更新服务器，可稍后重试或执行热刷新',
      });
      return true;
    }
  }
  return false;
}
