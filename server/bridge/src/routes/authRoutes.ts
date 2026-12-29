// Node Bridge 平台账号登录、会话持久化与资料库同步路由（与 Rust Bridge 完全协议对齐）。

import fs from 'node:fs';
import path from 'node:path';
import type http from 'node:http';
import QRCode from 'qrcode';
import type { PluginHostManager } from '../runtime/pluginHost.js';

interface SavedSession {
  credentials: Record<string, string>;
  profile?: unknown;
  membership?: unknown;
  updatedAt: number;
}

export class NodeAuthSessionStore {
  private readonly filePath: string;
  private sessions: Record<string, SavedSession> = {};
  private readonly failedRestores = new Set<string>();

  markRestoreFailed(sourceId: string): void {
    this.failedRestores.add(sourceId);
  }

  constructor(dataDir: string) {
    this.filePath = path.join(dataDir, 'auth-sessions.json');
    try {
      if (fs.existsSync(this.filePath)) {
        this.sessions = JSON.parse(fs.readFileSync(this.filePath, 'utf-8')) as Record<string, SavedSession>;
      }
    } catch {
      this.sessions = {};
    }
  }

  private persist(): void {
    try {
      fs.writeFileSync(this.filePath, JSON.stringify(this.sessions, null, 2), 'utf-8');
    } catch {
      // 忽略持久化错误
    }
  }

  get(sourceId: string): SavedSession | undefined {
    return !this.failedRestores.has(sourceId) && Object.hasOwn(this.sessions, sourceId) ? this.sessions[sourceId] : undefined;
  }

  listIds(): string[] {
    return Object.keys(this.sessions);
  }

  save(sourceId: string, credentials: Record<string, string>, profile?: unknown, membership?: unknown): void {
    this.failedRestores.delete(sourceId);
    this.sessions[sourceId] = { credentials, profile, membership, updatedAt: Date.now() };
    this.persist();
  }

  remove(sourceId: string): void {
    delete this.sessions[sourceId];
    this.persist();
  }
}

function toStringMap(raw: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  if (typeof raw === 'string' && raw.trim()) {
    out.cookie = raw.trim();
  } else if (raw && typeof raw === 'object') {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (v !== undefined && v !== null) out[k] = String(v);
    }
  }
  return out;
}

function stripDataUrl(raw?: string): string | undefined {
  if (!raw || !raw.trim()) return undefined;
  const idx = raw.indexOf('base64,');
  return idx >= 0 ? raw.slice(idx + 7).trim() : raw.trim();
}

export async function restoreNodeSavedSessions(
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore
): Promise<void> {
  for (const id of authStore.listIds()) {
    const sess = authStore.get(id);
    if (!sess || !pluginManager.getSourceRuntime(id)) continue;
    const restored = await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [sess.credentials])
      .catch(() => false);
    if (restored === false || (restored as { ok?: boolean } | null)?.ok === false) {
      authStore.markRestoreFailed(id);
    }
  }
}

async function buildAuthState(
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  sourceId: string
): Promise<Record<string, unknown>> {
  const rt = pluginManager.getSourceRuntime(sourceId);
  const auth = rt?.capabilities?.['auth@1'] as Record<string, unknown> | undefined;
  const authorizeUrl = typeof auth?.webLoginAuthorizeUrl === 'string' ? auth.webLoginAuthorizeUrl.trim() : '';
  const saved = authStore.get(sourceId);
  const hasProfile = typeof auth?.getProfile === 'function';
  let profile: unknown = saved?.profile ?? null;
  let membership: unknown = saved?.membership ?? null;
  let loggedIn = Boolean(saved);

  if (saved && !profile && hasProfile) {
    profile = await pluginManager
      .invokeCapability(sourceId, 'auth@1', 'getProfile', [saved.credentials])
      .catch(() => null);
    membership = await pluginManager
      .invokeCapability(sourceId, 'auth@1', 'getMembership', [saved.credentials])
      .catch(() => null);
    if (profile || membership) authStore.save(sourceId, saved.credentials, profile, membership);
  }

  return {
    sourceId,
    pluginId: rt?.pluginId,
    builtIn: false,
    enabled: Boolean(rt),
    supported: Boolean(auth),
    loggedIn,
    qr: typeof auth?.createQr === 'function' && typeof auth?.checkLogin === 'function',
    sms: typeof auth?.sendSmsCode === 'function' && typeof auth?.smsLogin === 'function',
    password: typeof auth?.passwordLogin === 'function',
    localQuick: typeof auth?.detectLocalAccounts === 'function' && typeof auth?.localQuickLogin === 'function',
    cookie: typeof auth?.restoreSession === 'function' || typeof auth?.credentialLogin === 'function',
    webLogin: Boolean(authorizeUrl || auth?.webLoginUrl),
    webLoginAuthorizeUrl: authorizeUrl || null,
    webLoginUrl: (auth?.webLoginUrl as string | undefined) ?? null,
    webLoginTitle: (auth?.webLoginTitle as string | undefined) ?? null,
    webLoginHint: (auth?.webLoginHint as string | undefined) ?? null,
    webLoginExtractScript: (auth?.webLoginExtractScript as string | undefined) ?? null,
    webLoginTokenLabel: (auth?.webLoginTokenLabel as string | undefined) ?? null,
    loginButtonLabel: (auth?.loginButtonLabel as string | undefined) ?? null,
    qrChannels: Array.isArray(auth?.qrChannels) ? auth.qrChannels : [],
    hasLibrary: Boolean(rt?.capabilities?.['library@1']),
    hasLogout: typeof auth?.logout === 'function',
    profile,
    membership,
    updatedAt: saved?.updatedAt ?? null,
  };
}

export async function tryHandleAuthRoutes(
  method: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  readJson: <T = Record<string, unknown>>(r: http.IncomingMessage) => Promise<T>,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void
): Promise<boolean> {
  const { pathname } = url;
  if (method === 'GET' && pathname === '/api/auth/summary') {
    const sources = pluginManager.listAllSources();
    const platforms = await Promise.all(
      sources.map(async (source) => ({
        source: { ...source, iconUrl: `/api/plugins/${encodeURIComponent(source.pluginId)}/icon` },
        auth: await buildAuthState(pluginManager, authStore, source.id),
      }))
    );
    sendJson(res, 200, { platforms });
    return true;
  }

  const stateMatch = /^\/api\/sources\/([^/]+)\/auth\/state$/.exec(pathname);
  if (method === 'GET' && stateMatch) {
    const id = decodeURIComponent(stateMatch[1]!);
    if (!pluginManager.getSourceRuntime(id)) {
      sendJson(res, 404, { error: `音源未启用或不存在: ${id}` });
      return true;
    }
    sendJson(res, 200, await buildAuthState(pluginManager, authStore, id));
    return true;
  }

  const qrCreateMatch = /^\/api\/sources\/([^/]+)\/auth\/qr\/create$/.exec(pathname);
  if (method === 'POST' && qrCreateMatch) {
    const id = decodeURIComponent(qrCreateMatch[1]!);
    const body = await readJson<{ channel?: string }>(req).catch(() => ({} as { channel?: string }));
    const raw = (await pluginManager.invokeCapability(
      id,
      'auth@1',
      'createQr',
      body.channel ? [body.channel] : []
    )) as Record<string, unknown>;
    let imageBase64 = stripDataUrl((raw?.imageBase64 ?? raw?.qrImageBase64) as string | undefined);
    const qrUrl = raw?.url ?? raw?.qrUrl ?? raw?.qrcode;
    let qrSvg: string | null = null;
    if (typeof qrUrl === 'string' && qrUrl) {
      const [svg, png] = await Promise.all([
        QRCode.toString(qrUrl, { type: 'svg' }).catch(() => null),
        imageBase64
          ? Promise.resolve(null)
          : QRCode.toDataURL(qrUrl).then((dataUrl) => stripDataUrl(dataUrl) ?? null).catch(() => null),
      ]);
      qrSvg = svg;
      imageBase64 = imageBase64 ?? png ?? undefined;
    }
    sendJson(res, 200, {
      key: String(raw?.key ?? raw?.sessionId ?? ''),
      url: (qrUrl ?? null) as string | null,
      imageBase64: imageBase64 ?? null,
      imageDataUrl: imageBase64 ? `data:image/png;base64,${imageBase64}` : null,
      qrSvg,
      prompt: (raw?.prompt ?? raw?.message ?? null) as string | null,
    });
    return true;
  }

  const qrPollMatch = /^\/api\/sources\/([^/]+)\/auth\/qr\/poll$/.exec(pathname);
  if (method === 'POST' && qrPollMatch) {
    const id = decodeURIComponent(qrPollMatch[1]!);
    const body = await readJson<{ key: string }>(req);
    const raw = (await pluginManager.invokeCapability(id, 'auth@1', 'checkLogin', [body.key])) as Record<
      string,
      unknown
    >;
    const status = String(raw?.status ?? 'waiting');
    if (status === 'confirmed' || status === 'success') {
      const creds = toStringMap(raw?.credentials);
      await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [creds]).catch(() => undefined);
      const profile =
        (await pluginManager.invokeCapability(id, 'auth@1', 'getProfile', [creds]).catch(() => null)) ??
        (raw?.nickname ? { nickname: String(raw.nickname) } : null);
      const membership = await pluginManager
        .invokeCapability(id, 'auth@1', 'getMembership', [creds])
        .catch(() => null);
      authStore.save(id, creds, profile, membership);
      sendJson(res, 200, { status: 'confirmed', nickname: raw?.nickname ?? null, profile, membership });
      return true;
    }
    sendJson(res, 200, { status, nickname: raw?.nickname ?? null, message: raw?.message ?? null });
    return true;
  }

  const qrCancelMatch = /^\/api\/sources\/([^/]+)\/auth\/qr\/cancel$/.exec(pathname);
  if (method === 'POST' && qrCancelMatch) {
    const id = decodeURIComponent(qrCancelMatch[1]!);
    const body = await readJson<{ key: string }>(req);
    await pluginManager.invokeCapability(id, 'auth@1', 'cancelQr', [body.key]).catch(() => undefined);
    sendJson(res, 200, { ok: true });
    return true;
  }

  const smsSendMatch = /^\/api\/sources\/([^/]+)\/auth\/sms\/send$/.exec(pathname);
  if (method === 'POST' && smsSendMatch) {
    const id = decodeURIComponent(smsSendMatch[1]!);
    const body = await readJson<{ phone: string; countryCode?: string }>(req);
    const result = await pluginManager.invokeCapability(id, 'auth@1', 'sendSmsCode', [
      { phone: body.phone.trim(), countryCode: body.countryCode || '86' },
    ]);
    sendJson(res, 200, { ok: true, result });
    return true;
  }

  const smsLoginMatch = /^\/api\/sources\/([^/]+)\/auth\/sms\/login$/.exec(pathname);
  if (method === 'POST' && smsLoginMatch) {
    const id = decodeURIComponent(smsLoginMatch[1]!);
    const body = await readJson<{ phone: string; countryCode?: string; code: string }>(req);
    const raw = (await pluginManager.invokeCapability(id, 'auth@1', 'smsLogin', [
      { phone: body.phone.trim(), countryCode: body.countryCode || '86', code: body.code.trim() },
    ])) as Record<string, unknown>;
    const creds = toStringMap(raw?.credentials ?? raw);
    await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [creds]).catch(() => undefined);
    const profile =
      (await pluginManager.invokeCapability(id, 'auth@1', 'getProfile', [creds]).catch(() => null)) ??
      (raw?.nickname ? { nickname: String(raw.nickname) } : null);
    const membership = await pluginManager
      .invokeCapability(id, 'auth@1', 'getMembership', [creds])
      .catch(() => null);
    authStore.save(id, creds, profile, membership);
    sendJson(res, 200, { ok: true, loggedIn: true, profile, membership });
    return true;
  }

  const pwdMatch = /^\/api\/sources\/([^/]+)\/auth\/password$/.exec(pathname);
  if (method === 'POST' && pwdMatch) {
    const id = decodeURIComponent(pwdMatch[1]!);
    const body = await readJson<{ phone: string; password: string; countryCode?: string }>(req);
    const raw = (await pluginManager.invokeCapability(id, 'auth@1', 'passwordLogin', [
      { phone: body.phone.trim(), password: body.password, countryCode: body.countryCode || '86' },
    ])) as Record<string, unknown>;
    const creds = toStringMap(raw?.credentials ?? raw);
    await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [creds]).catch(() => undefined);
    const profile = (await pluginManager.invokeCapability(id, 'auth@1', 'getProfile', [creds]).catch(() => null)) ?? (raw?.nickname ? { nickname: String(raw.nickname) } : null);
    const membership = await pluginManager.invokeCapability(id, 'auth@1', 'getMembership', [creds]).catch(() => null);
    authStore.save(id, creds, profile, membership);
    sendJson(res, 200, { ok: true, loggedIn: true, profile, membership });
    return true;
  }

  const localAccMatch = /^\/api\/sources\/([^/]+)\/auth\/local-accounts$/.exec(pathname);
  if (method === 'GET' && localAccMatch) {
    const id = decodeURIComponent(localAccMatch[1]!);
    const data = await pluginManager.invokeCapability(id, 'auth@1', 'detectLocalAccounts', []).catch(() => ({
      supported: false,
      protocolAvailable: false,
      accounts: [],
    }));
    sendJson(res, 200, data);
    return true;
  }

  const localQuickMatch = /^\/api\/sources\/([^/]+)\/auth\/local-quick$/.exec(pathname);
  if (method === 'POST' && localQuickMatch) {
    const id = decodeURIComponent(localQuickMatch[1]!);
    const body = await readJson<{ uin: string; sessionToken: string }>(req);
    const raw = (await pluginManager.invokeCapability(id, 'auth@1', 'localQuickLogin', [
      { uin: body.uin.trim(), sessionToken: body.sessionToken.trim() },
    ])) as Record<string, unknown>;
    const creds = toStringMap(raw?.credentials ?? raw);
    await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [creds]).catch(() => undefined);
    const profile = (await pluginManager.invokeCapability(id, 'auth@1', 'getProfile', [creds]).catch(() => null)) ?? (raw?.nickname ? { nickname: String(raw.nickname) } : null);
    const membership = await pluginManager.invokeCapability(id, 'auth@1', 'getMembership', [creds]).catch(() => null);
    authStore.save(id, creds, profile, membership);
    sendJson(res, 200, { ok: true, loggedIn: true, profile, membership });
    return true;
  }

  const cookieMatch = /^\/api\/sources\/([^/]+)\/auth\/cookie$/.exec(pathname);
  if (method === 'POST' && cookieMatch) {
    const id = decodeURIComponent(cookieMatch[1]!);
    const body = await readJson<{ cookie?: string; credentials?: Record<string, string> }>(req);
    const creds = toStringMap(body.credentials);
    if (body.cookie?.trim()) creds.cookie = body.cookie.trim();
    if (Object.keys(creds).length === 0) {
      sendJson(res, 400, { error: '请填写有效的 Cookie 或凭据内容' });
      return true;
    }
    // 先校验再写入沙盒。未提供校验方法的旧插件仍可恢复会话，校验异常不能视作成功。
    const auth = pluginManager.getSourceRuntime(id)?.capabilities['auth@1'];
    if (
      typeof auth?.webLoginAuthorizeUrl === 'string' &&
      auth.webLoginAuthorizeUrl.trim() &&
      (typeof auth.validate !== 'function' || typeof auth.restoreSession !== 'function')
    ) {
      sendJson(res, 400, { error: '插件缺少网页授权校验或会话恢复方法' });
      return true;
    }
    if (typeof auth?.validate === 'function') {
      const valid = await pluginManager.invokeCapability(id, 'auth@1', 'validate', [creds]).catch(() => false);
      if (valid !== true) {
        sendJson(res, 401, { error: '凭据校验未通过或已失效' });
        return true;
      }
    }
    const restored = await pluginManager.invokeCapability(id, 'auth@1', 'restoreSession', [creds]).catch(() => false);
    if (restored === false || (restored as { ok?: boolean } | null)?.ok === false) {
      sendJson(res, 401, { error: '恢复登录会话失败' });
      return true;
    }
    const profile = await pluginManager.invokeCapability(id, 'auth@1', 'getProfile', [creds]).catch(() => null);
    const membership = await pluginManager
      .invokeCapability(id, 'auth@1', 'getMembership', [creds])
      .catch(() => null);
    authStore.save(id, creds, profile, membership);
    sendJson(res, 200, { ok: true, loggedIn: true, profile, membership });
    return true;
  }

  const logoutMatch = /^\/api\/sources\/([^/]+)\/auth\/logout$/.exec(pathname);
  if (method === 'POST' && logoutMatch) {
    const id = decodeURIComponent(logoutMatch[1]!);
    const saved = authStore.get(id);
    if (saved) await pluginManager.invokeCapability(id, 'auth@1', 'revoke', [saved.credentials]).catch(() => undefined);
    await pluginManager.invokeCapability(id, 'auth@1', 'logout', []).catch(() => undefined);
    authStore.remove(id);
    sendJson(res, 200, { ok: true, loggedIn: false });
    return true;
  }

  const libMatch = /^\/api\/sources\/([^/]+)\/library$/.exec(pathname);
  if (method === 'GET' && libMatch) {
    const id = decodeURIComponent(libMatch[1]!);
    const rt = pluginManager.getSourceRuntime(id);
    if (!rt) {
      sendJson(res, 404, { error: `音源未启用或不存在: ${id}` });
      return true;
    }
    const tag = (v: unknown) =>
      (Array.isArray(v) ? v : []).map((x) =>
        x && typeof x === 'object' ? { ...(x as Record<string, unknown>), sourceId: id, sourceName: rt.name } : x
      );
    const library = rt.capabilities['library@1'];
    const summary = url.searchParams.get('summary') === 'true';
    const canList = typeof library?.getUserPlaylists === 'function';
    const full = typeof library?.getUserLibrary === 'function' && (!summary || !canList)
      ? await pluginManager.invokeCapability(id, 'library@1', 'getUserLibrary', []).catch(() => null)
      : null;
    if (summary) {
      // 首页只请求歌单摘要。旧插件只有完整接口时也不向客户端返回曲目。
      const page = canList
        ? await pluginManager.invokeCapability(id, 'library@1', 'getUserPlaylists', []).catch(() => null)
        : full;
      const data = page as { playlists?: unknown; items?: unknown } | null;
      const rows = Array.isArray(page) ? page : data?.playlists ?? data?.items;
      if (!Array.isArray(rows) || rows.some((row) => !row || typeof row !== 'object')) {
        sendJson(res, 502, { error: '暂时无法获取歌单摘要' });
        return true;
      }
      const playlists = tag(rows.map(({ tracks, songs, items, ...metadata }) => metadata));
      sendJson(res, 200, { sourceId: id, playlists });
      return true;
    }
    const pageRows = (value: unknown) => {
      const page = value as Record<string, unknown> | null;
      return [value, page?.items, page?.songs, page?.playlists].find(Array.isArray);
    };
    const fields = ['playlists', 'likedSongs', 'albums', 'artists', 'recentSongs'];
    const data = full as Record<string, unknown> | null;
    let pages = fields.map((field) => pageRows(data?.[field]));
    if (!pages.some(Boolean)) {
      // 兼容只实现单项接口的插件，真实的空列表也属于有效响应。
      const methods = ['getUserPlaylists', 'getLikedSongs', 'getUserAlbums', 'getFollowedArtists', 'getRecentSongs'];
      pages = await Promise.all(
        methods.map((name) =>
          pluginManager
            .invokeCapability(id, 'library@1', name, name === 'getRecentSongs' ? [50] : [])
            .then(pageRows)
            .catch(() => undefined)
        )
      );
    }
    if (!pages.some(Boolean)) {
      sendJson(res, 502, { error: '暂时无法获取资料库' });
      return true;
    }
    sendJson(res, 200, { sourceId: id, ...Object.fromEntries(fields.map((field, i) => [field, tag(pages[i])])) });
    return true;
  }

  return false;
}
