// 插件网页授权仅接收当前弹窗、预期来源和本次随机状态对应的一条授权结果。

import type { authApi } from './bridge/auth';

const AUTHORIZATION_LIFETIME_MS = 5 * 60 * 1000;
const utf8 = new TextEncoder();

export function manualLoginHint(raw: unknown): string | null {
  if (typeof raw !== 'string' || /F\s*12|控制台|开发者工具|命令|脚本|devtools|console|document\.cookie/i.test(raw)) {
    return null;
  }
  return raw.trim() || null;
}

export function loginEndpoint(raw: unknown): URL | null {
  if (
    typeof raw !== 'string' ||
    raw.length > 4096 ||
    utf8.encode(raw).length > 4096 ||
    !/^https:\/\/[^/?#@%\\]+(?:[/?]|$)/i.test(raw) ||
    /[\s\p{Cc}\\#]/u.test(raw)
  ) {
    return null;
  }
  try {
    const url = new URL(raw);
    return url.hostname && !url.username && !url.password && url.port !== '0' ? url : null;
  } catch {
    return null;
  }
}

type Grant = { credential: string } | { error: 'cancelled' | 'expired' | 'invalid' | 'blocked' | 'insecure' };

function parseGrant(data: unknown, state: string): Grant | null {
  if (!data || typeof data !== 'object' || Array.isArray(data)) return null;
  const message = data as Record<string, unknown>;
  if (message.type !== 'codaomni-auth' || message.state !== state) return null;
  if (Object.keys(message).length !== 3) return { error: 'invalid' };
  if (message.error === 'cancelled') return { error: 'cancelled' };
  const { credential } = message;
  if (
    typeof credential !== 'string' ||
    !credential ||
    credential.length > 8192 ||
    credential.trim() !== credential ||
    /[\p{Cc}\p{Cs}\uFFFD]/u.test(credential) ||
    utf8.encode(credential).length > 8192
  ) {
    return { error: 'invalid' };
  }
  return { credential };
}

export async function openWebAuthorization(
  address: string,
  signal: AbortSignal,
  host: Window = window
): Promise<Grant> {
  if (signal.aborted) return { error: 'cancelled' };
  const endpoint = loginEndpoint(address);
  if (!endpoint) return { error: 'invalid' };
  const origin = host.location.origin;
  if (!host.isSecureContext || !/^https?:\/\//.test(origin)) return { error: 'insecure' };
  const bytes = host.crypto.getRandomValues(new Uint8Array(16));
  const state = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
  endpoint.hash = new URLSearchParams({ state, client: 'web', origin }).toString();
  const popup = host.open(endpoint.href, '_blank', 'popup=yes,width=540,height=740');
  if (!popup) return { error: 'blocked' };

  const expiresAt = Date.now() + AUTHORIZATION_LIFETIME_MS;
  return new Promise((resolve) => {
    let finished = false;
    const finish = (result: Grant) => {
      if (finished) return;
      finished = true;
      host.clearInterval(timer);
      host.removeEventListener('message', receive);
      host.removeEventListener('pagehide', cancel);
      signal.removeEventListener('abort', cancel);
      resolve(result);
      if (!popup.closed) popup.close();
    };
    const cancel = () => finish({ error: 'cancelled' });
    const check = () => {
      if (Date.now() >= expiresAt) finish({ error: 'expired' });
      else if (popup.closed || signal.aborted) cancel();
    };
    const receive = (event: MessageEvent) => {
      if (event.origin !== endpoint.origin || event.source !== popup) return;
      // 后台标签页可能暂停计时器，收到消息时也必须检查有效期。
      check();
      if (finished) return;
      const result = parseGrant(event.data, state);
      if (result) finish(result);
    };
    const timer = host.setInterval(check, 500);
    host.addEventListener('message', receive);
    host.addEventListener('pagehide', cancel);
    signal.addEventListener('abort', cancel, { once: true });
  });
}

// 等待用户授权期间插件可能已停用、被卸载或被同名音源替换，提交前重新核对。
export async function bindWebAuthorization(
  api: Pick<typeof authApi, 'getAuthState' | 'cookieLogin'>,
  target: { id: string; pluginId: string },
  address: string,
  credential: string,
  signal: AbortSignal
) {
  signal.throwIfAborted();
  const current = await api.getAuthState(target.id, signal);
  signal.throwIfAborted();
  if (
    current.sourceId !== target.id ||
    !target.pluginId ||
    current.pluginId !== target.pluginId ||
    !current.supported ||
    !current.enabled ||
    current.loggedIn ||
    current.webLoginAuthorizeUrl !== address
  ) {
    return null;
  }
  return api.cookieLogin(target.id, credential, undefined, signal);
}
