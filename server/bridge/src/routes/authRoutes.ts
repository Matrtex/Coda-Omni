// Node Bridge 平台账号登录、会话持久化与资料库同步路由（与 Rust Bridge 完全协议对齐）。

import type http from 'node:http';
import QRCode from 'qrcode';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import { LoginRequired, NodeAuthSessionStore, readProfileField, rejectedLogin, SessionConflict } from './authSessions.js';
import {
  handleNodePasswordLogin,
  handleNodeTwoFactorSend,
  inspectTwoStepMethods,
  type PasswordLoginPayload,
  type TwoFactorSendPayload,
} from './authDirect.js';
export { NodeAuthSessionStore };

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

interface LoginBody {
  cookie?: string;
  credentials?: Record<string, string>;
  key?: string;
  phone?: string;
  password?: string;
  code?: string;
  countryCode?: string;
  uin?: string;
  sessionToken?: string;
}

function changeAccount(authStore: NodeAuthSessionStore, id: string, action: string, body: LoginBody) {
  return authStore.change(id, async ({ auth, invoke, invalidate, commit, remove }) => {
    if (action === 'logout') {
      const saved = authStore.get(id);
      remove();
      if (saved) await invoke('revoke', saved.credentials).catch(() => undefined);
      await invoke('logout').catch(() => undefined);
      return { ok: true, loggedIn: false };
    }

    let raw: Record<string, unknown> | undefined;
    let creds: Record<string, string>;
    if (action === 'cookie') {
      creds = toStringMap(body.credentials);
      if (body.cookie?.trim()) creds.cookie = body.cookie.trim();
      if (!Object.keys(creds).length) return { error: '请填写有效的 Cookie 或凭据内容', statusCode: 400 };
      if (typeof auth.webLoginAuthorizeUrl === 'string' && auth.webLoginAuthorizeUrl.trim() &&
          (typeof auth.validate !== 'function' || typeof auth.restoreSession !== 'function')) {
        return { error: '插件缺少网页授权校验或会话恢复方法', statusCode: 400 };
      }
      invalidate();
      if (typeof auth.validate === 'function' && await invoke('validate', creds).catch(() => false) !== true) {
        return { error: '凭据校验未通过或已失效', statusCode: 401 };
      }
    } else {
      if (action === 'qr/poll') {
        try {
          raw = await invoke('checkLogin', body.key) as Record<string, unknown>;
        } catch (error) {
          invalidate();
          throw error;
        }
        const status = String(raw?.status ?? 'waiting');
        if (status !== 'confirmed' && status !== 'success') {
          return { status, nickname: raw?.nickname ?? null, message: raw?.message ?? null };
        }
        invalidate();
      } else {
        const { phone, code, password, uin, sessionToken, countryCode = '86' } = body;
        let method: string;
        let params: Record<string, string>;
        if (action === 'local-quick') {
          if (!uin?.trim() || !sessionToken?.trim()) return { error: '缺少本地账号凭据', statusCode: 400 };
          method = 'localQuickLogin';
          params = { uin: uin.trim(), sessionToken: sessionToken.trim() };
        } else if (action === 'sms/login') {
          if (!phone?.trim() || !code?.trim()) return { error: '缺少手机号或验证码', statusCode: 400 };
          method = 'smsLogin';
          params = { phone: phone.trim(), countryCode, code: code.trim() };
        } else {
          if (!phone?.trim() || !password) return { error: '缺少手机号或密码', statusCode: 400 };
          method = 'passwordLogin';
          params = { phone: phone.trim(), countryCode, password };
        }
        invalidate();
        raw = await invoke(method, params) as Record<string, unknown>;
      }
      creds = toStringMap(raw?.credentials ?? (action === 'qr/poll' ? undefined : raw));
      if (rejectedLogin(raw) || !Object.keys(creds).length) return { error: '未确认登录凭据', statusCode: 401 };
    }

    if (action === 'cookie' || typeof auth.restoreSession === 'function') {
      const restored = await invoke('restoreSession', creds).catch(() => false);
      if (rejectedLogin(restored)) return { error: '恢复登录会话失败', statusCode: 401 };
    }
    const profile = (await readProfileField(invoke('getProfile', creds))) ??
      (raw?.nickname ? { nickname: String(raw.nickname) } : null);
    const membership = await readProfileField(invoke('getMembership', creds));
    commit(creds, profile, membership);
    return action === 'qr/poll'
      ? { status: 'confirmed', nickname: raw?.nickname ?? null, profile, membership }
      : { ok: true, loggedIn: true, profile, membership };
  });
}

async function buildAuthState(
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  sourceId: string
): Promise<Record<string, unknown>> {
  const rt = pluginManager.getSourceRuntime(sourceId);
  const auth = rt?.capabilities?.['auth@1'] as Record<string, unknown> | undefined;
  const authorizeUrl = typeof auth?.webLoginAuthorizeUrl === 'string' ? auth.webLoginAuthorizeUrl.trim() : '';
  let saved = authStore.get(sourceId);
  if (saved && !saved.profile && typeof auth?.getProfile === 'function') {
    await authStore.refreshProfile(sourceId, saved);
    saved = authStore.get(sourceId);
  }

  return {
    sourceId,
    pluginId: rt?.pluginId,
    builtIn: false,
    enabled: Boolean(rt),
    supported: Boolean(auth),
    loggedIn: Boolean(saved),
    qr: typeof auth?.createQr === 'function' && typeof auth?.checkLogin === 'function',
    sms: typeof auth?.sendSmsCode === 'function' && typeof auth?.smsLogin === 'function',
    password: inspectTwoStepMethods(auth).hasPasswordLogin || inspectTwoStepMethods(auth).twoStep,
    twoStep: inspectTwoStepMethods(auth).twoStep,
    twoStepSendMethod: inspectTwoStepMethods(auth).twoStepSendMethod,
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
    profile: saved?.profile ?? null,
    membership: saved?.membership ?? null,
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

  const changeMatch = /^\/api\/sources\/([^/]+)\/auth\/(qr\/poll|sms\/login|local-quick|cookie|logout)$/.exec(pathname);
  if (method === 'POST' && changeMatch) {
    const id = decodeURIComponent(changeMatch[1]!);
    const action = changeMatch[2]!;
    const body = action === 'logout' ? {} : await readJson<LoginBody>(req);
    try {
      const result = await changeAccount(authStore, id, action, body);
      if (result.statusCode) sendJson(res, result.statusCode, { error: result.error });
      else sendJson(res, 200, result);
    } catch (error) {
      if (error instanceof LoginRequired) {
        sendJson(res, 401, { code: 'login_required', error: '账号授权已失效，请重新登录' });
        return true;
      }
      if (!(error instanceof SessionConflict)) throw error;
      sendJson(res, 409, { code: 'account_changed', error: '账号或插件已变化，请刷新后重试' });
    }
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

  const pwdMatch = /^\/api\/sources\/([^/]+)\/auth\/password$/.exec(pathname);
  if (method === 'POST' && pwdMatch) {
    const id = decodeURIComponent(pwdMatch[1]!);
    const body = await readJson<PasswordLoginPayload>(req);
    try {
      await handleNodePasswordLogin(id, body, res, pluginManager, authStore, toStringMap, sendJson);
    } catch (error) {
      if (error instanceof LoginRequired) {
        sendJson(res, 401, { code: 'login_required', error: '账号授权已失效，请重新登录' });
        return true;
      }
      if (!(error instanceof SessionConflict)) throw error;
      sendJson(res, 409, { code: 'account_changed', error: '账号或插件已变化，请刷新后重试' });
    }
    return true;
  }

  const tfSendMatch = /^\/api\/sources\/([^/]+)\/auth\/two-factor\/send$/.exec(pathname);
  if (method === 'POST' && tfSendMatch) {
    const id = decodeURIComponent(tfSendMatch[1]!);
    const body = await readJson<TwoFactorSendPayload>(req);
    await handleNodeTwoFactorSend(id, body, res, pluginManager, sendJson);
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
