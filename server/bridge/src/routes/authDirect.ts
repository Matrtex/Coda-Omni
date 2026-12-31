// Node Bridge 通用密码与两步 2FA 挑战、渠道切换及重发辅助逻辑（与 Rust Bridge 协议对齐）。

import type http from 'node:http';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import { type NodeAuthSessionStore, readProfileField, rejectedLogin } from './authSessions.js';

export interface PasswordLoginPayload {
  phone?: string;
  email?: string;
  account?: string;
  password?: string;
  countryCode?: string;
  twoFactor?: string;
  code?: string;
  pendingToken?: string;
  preferTwoStep?: boolean;
  interactive?: boolean;
  challengeAction?: string;
  channel?: string;
  targetId?: string;
  resend?: boolean;
  switchChannel?: string;
}

export interface TwoFactorSendPayload {
  pendingToken?: string;
  channel?: string;
  targetId?: string;
  challengeAction?: string;
}

function cleanStr(v: unknown): string | undefined {
  return typeof v === 'string' && v.trim() ? v.trim() : undefined;
}

export function inspectTwoStepMethods(auth: Record<string, unknown> | undefined) {
  const tf = auth?.twoFactorChallenge && typeof auth.twoFactorChallenge === 'object'
    ? (auth.twoFactorChallenge as Record<string, unknown>)
    : undefined;
  const twoStepBeginMethod =
    typeof auth?.beginTwoStepLogin === 'function'
      ? 'beginTwoStepLogin'
      : typeof auth?.storeLoginBegin === 'function'
        ? 'storeLoginBegin'
        : null;
  const customVerify = cleanStr(tf?.verifyMethod);
  const twoStepVerifyMethod =
    customVerify && typeof auth?.[customVerify] === 'function'
      ? customVerify
      : typeof auth?.verifyTwoStepLogin === 'function'
        ? 'verifyTwoStepLogin'
        : typeof auth?.storeLoginVerify === 'function'
          ? 'storeLoginVerify'
          : null;
  const customSend = cleanStr(tf?.sendMethod);
  const twoStepSendMethod =
    customSend && typeof auth?.[customSend] === 'function'
      ? customSend
      : typeof auth?.sendTwoFactorCode === 'function'
        ? 'sendTwoFactorCode'
        : typeof auth?.storeLoginSendCode === 'function'
          ? 'storeLoginSendCode'
          : null;
  const hasPasswordLogin = typeof auth?.passwordLogin === 'function';
  const twoStep = Boolean(twoStepBeginMethod && twoStepVerifyMethod);
  return { hasPasswordLogin, twoStep, twoStepBeginMethod, twoStepVerifyMethod, twoStepSendMethod };
}

function isTwoFactorSendRequest(body: PasswordLoginPayload): boolean {
  const hasToken = Boolean(cleanStr(body.pendingToken));
  const hasCode = Boolean(cleanStr(body.twoFactor) ?? cleanStr(body.code));
  if (!hasToken || hasCode) return false;
  return Boolean(
    cleanStr(body.challengeAction) ||
      body.resend === true ||
      cleanStr(body.channel) ||
      cleanStr(body.switchChannel) ||
      cleanStr(body.targetId)
  );
}

function buildPasswordPayload(body: PasswordLoginPayload): Record<string, unknown> {
  const phone = cleanStr(body.phone);
  const email = cleanStr(body.email);
  const account = cleanStr(body.account);
  const resolvedAccount = email ?? account ?? phone ?? '';
  const resolvedEmail = email ?? (resolvedAccount.includes('@') ? resolvedAccount : undefined);
  const code = cleanStr(body.twoFactor) ?? cleanStr(body.code);
  const pendingToken = cleanStr(body.pendingToken);
  const channel = cleanStr(body.channel) ?? cleanStr(body.switchChannel);
  const out: Record<string, unknown> = {
    phone: phone ?? resolvedAccount,
    account: resolvedAccount,
    password: body.password ?? '',
    countryCode: cleanStr(body.countryCode) ?? '86',
  };
  if (resolvedEmail) out.email = resolvedEmail;
  if (code) {
    out.twoFactor = code;
    out.code = code;
  }
  if (pendingToken) out.pendingToken = pendingToken;
  if (typeof body.preferTwoStep === 'boolean') {
    out.preferTwoStep = body.preferTwoStep;
    if (body.preferTwoStep && body.interactive === undefined) out.interactive = false;
  }
  if (typeof body.interactive === 'boolean') out.interactive = body.interactive;
  if (cleanStr(body.challengeAction)) out.challengeAction = cleanStr(body.challengeAction);
  if (channel) out.channel = channel;
  if (cleanStr(body.switchChannel)) out.switchChannel = cleanStr(body.switchChannel);
  if (cleanStr(body.targetId)) out.targetId = cleanStr(body.targetId);
  if (typeof body.resend === 'boolean') out.resend = body.resend;
  return out;
}

function sendChallengeOrFailure(
  res: http.ServerResponse,
  raw: Record<string, unknown> | null | undefined,
  allowAuth: boolean,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void
): boolean {
  if (raw?.needsTwoFactor === true || raw?.requiresTwoFactor === true) {
    sendJson(res, 200, { ...raw, ok: false, loggedIn: false, needsTwoFactor: true });
    return true;
  }
  if (!allowAuth) {
    const message =
      cleanStr(raw?.message) ??
      cleanStr(raw?.error) ??
      (raw?.ok === true ? '验证码发送接口不可直接完成登录' : '发送验证码失败');
    const payload: Record<string, unknown> = { ok: false, loggedIn: false, error: message, message };
    if (cleanStr(raw?.code)) payload.code = cleanStr(raw?.code);
    if (typeof raw?.needsTwoFactor === 'boolean') payload.needsTwoFactor = raw.needsTwoFactor;
    sendJson(res, 401, payload);
    return true;
  }
  if (!raw || raw.ok === false || raw.loggedIn === false) {
    const message = cleanStr(raw?.message) ?? cleanStr(raw?.error) ?? '登录验证未通过';
    const payload: Record<string, unknown> = { ok: false, loggedIn: false, error: message, message };
    if (cleanStr(raw?.code)) payload.code = cleanStr(raw?.code);
    if (typeof raw?.needsTwoFactor === 'boolean') payload.needsTwoFactor = raw.needsTwoFactor;
    sendJson(res, 401, payload);
    return true;
  }
  return false;
}

export async function handleNodePasswordLogin(
  id: string,
  body: PasswordLoginPayload,
  res: http.ServerResponse,
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  toStringMap: (raw: unknown) => Record<string, string>,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void
): Promise<void> {
  const isSend = isTwoFactorSendRequest(body);
  const preferTwoStep = body.preferTwoStep === true || body.interactive === false;
  const hasToken = Boolean(cleanStr(body.pendingToken));
  const hasCode = Boolean(cleanStr(body.twoFactor) ?? cleanStr(body.code));

  if (isSend) {
    const auth = pluginManager.getSourceRuntime(id)?.capabilities?.['auth@1'] as Record<string, unknown> | undefined;
    const info = inspectTwoStepMethods(auth);
    const method = info.twoStepSendMethod ?? 'passwordLogin';
    const raw = (await pluginManager.invokeCapability(id, 'auth@1', method, [buildPasswordPayload(body)])) as
      | Record<string, unknown>
      | null;
    sendChallengeOrFailure(res, raw, false, sendJson);
    return;
  }

  await authStore.change(id, async ({ auth, invoke, invalidate, commit }) => {
    const info = inspectTwoStepMethods(auth);
    let method = 'passwordLogin';
    if (hasToken && info.twoStepVerifyMethod && (!info.hasPasswordLogin || preferTwoStep)) {
      method = info.twoStepVerifyMethod;
    } else if (!hasToken && !hasCode && info.twoStepBeginMethod && (!info.hasPasswordLogin || preferTwoStep)) {
      method = info.twoStepBeginMethod;
    }

    invalidate();
    const raw = (await invoke(method, buildPasswordPayload(body))) as Record<string, unknown> | null;
    if (sendChallengeOrFailure(res, raw, true, sendJson)) return;
    if (raw?.ok !== true && !raw?.credentials) {
      sendJson(res, 401, { ok: false, loggedIn: false, error: '登录验证未通过', message: '登录验证未通过' });
      return;
    }
    const creds = toStringMap(raw?.credentials ?? raw);
    if (!Object.keys(creds).length) {
      sendJson(res, 401, { ok: false, loggedIn: false, error: '未确认登录凭据', message: '未确认登录凭据' });
      return;
    }
    if (typeof auth.restoreSession === 'function') {
      const restored = await invoke('restoreSession', creds).catch(() => false);
      if (rejectedLogin(restored)) {
        sendJson(res, 401, { ok: false, loggedIn: false, error: '恢复登录会话失败', message: '恢复登录会话失败' });
        return;
      }
    }
    const profile =
      (await readProfileField(invoke('getProfile', creds))) ??
      (raw?.nickname ? { nickname: String(raw.nickname) } : null);
    const membership = await readProfileField(invoke('getMembership', creds));
    commit(creds, profile, membership);
    sendJson(res, 200, { ok: true, loggedIn: true, profile, membership });
  });
}

export async function handleNodeTwoFactorSend(
  id: string,
  body: TwoFactorSendPayload,
  res: http.ServerResponse,
  pluginManager: PluginHostManager,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void
): Promise<void> {
  const pendingToken = cleanStr(body.pendingToken);
  if (!pendingToken) {
    sendJson(res, 400, { error: '缺少双重认证挑战标识' });
    return;
  }
  const auth = pluginManager.getSourceRuntime(id)?.capabilities?.['auth@1'] as Record<string, unknown> | undefined;
  const info = inspectTwoStepMethods(auth);
  const channel = cleanStr(body.channel);
  const targetId = cleanStr(body.targetId);
  const action = cleanStr(body.challengeAction) ?? (channel || targetId ? 'switch_channel' : 'resend');
  const payload: Record<string, unknown> = { pendingToken, challengeAction: action, preferTwoStep: true };
  if (channel) payload.channel = channel;
  if (targetId) payload.targetId = targetId;
  const method = info.twoStepSendMethod ?? 'passwordLogin';
  const raw = (await pluginManager.invokeCapability(id, 'auth@1', method, [payload])) as
    | Record<string, unknown>
    | null;
  sendChallengeOrFailure(res, raw, false, sendJson);
}
