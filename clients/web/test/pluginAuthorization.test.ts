// 网页授权弹窗离线测试，覆盖回调来源、过期、取消、凭据字节边界与会话隔离。

import assert from 'node:assert/strict';
import test from 'node:test';
import {
  bindWebAuthorization,
  loginEndpoint,
  manualLoginHint,
  openWebAuthorization,
} from '../src/services/pluginAuthorization.js';
import type { SourceAuthState } from '../src/services/bridge/auth.js';

const endpoint = 'https://login.example.invalid:8443/grant?language=zh';
const origin = 'https://player.example.invalid';

test('保留插件配置提示，隐藏旧版控制台操作说明', () => {
  const hint = '插件尚未配置直接登录';
  assert.equal(manualLoginHint(hint), hint);
  for (const text of ['按 F12', '打开控制台', '执行命令', '运行脚本', 'DevTools', 'document.cookie']) {
    assert.equal(manualLoginHint(text), null);
  }
});

function browser(blocked = false) {
  const controller = new AbortController();
  const popup = {
    closed: false,
    close() {
      this.closed = true;
    },
  };
  const callbacks = new Map<string, (e: unknown) => void>();
  let request: URL | undefined;
  const host = {
    isSecureContext: true,
    location: { origin },
    crypto,
    open(address: string) {
      request = new URL(address);
      return blocked ? null : popup;
    },
    setInterval: (check: () => void) => callbacks.set('interval', check),
    clearInterval: () => callbacks.delete('interval'),
    addEventListener: (name: string, fn: (e: unknown) => void) => callbacks.set(name, fn),
    removeEventListener: (name: string) => callbacks.delete(name),
  } as unknown as Window;
  const result = openWebAuthorization(endpoint, controller.signal, host);
  assert.ok(request);
  const params = new URLSearchParams(request.hash.slice(1));
  const message = { type: 'codaomni-auth', state: params.get('state'), credential: 'opaque+/=' };
  const senderOrigin = request.origin;
  const send = (data: unknown, sender = senderOrigin, source: unknown = popup) =>
    callbacks.get('message')?.({ origin: sender, source, data });
  return { params, request, result, message, send, callbacks, popup, controller };
}

test('登录地址必须为完整 HTTPS 地址，拒绝用户信息、片段与浏览器容错解析', () => {
  for (const raw of [
    null, {}, '', '/grant', 'https:example.invalid', 'http://example.invalid', 'javascript:void(0)',
    'https://name@example.invalid', 'https://@example.invalid', 'https://example.invalid:0',
    'https://good.invalid\\@bad.invalid', 'https://%61.invalid', 'https://example.invalid\n',
    endpoint + '#', endpoint + '#state=x', endpoint + '测'.repeat(1400),
  ]) {
    assert.equal(loginEndpoint(raw), null);
  }
  assert.equal(loginEndpoint(endpoint)?.href, endpoint);
});

test('一次性状态只在片段中传递，窗口来源、原点和状态必须同时匹配', async () => {
  const { request, params, message, send, callbacks, popup, result } = browser();
  assert.equal(request.href.split('#')[0], endpoint);
  assert.equal(params.get('origin'), origin);
  assert.equal(params.get('client'), 'web');
  assert.match(message.state!, /^[a-f0-9]{32}$/);
  send(message, 'https://login.example.invalid');
  send(message, request.origin, {});
  send({ ...message, state: 'wrong' });
  send({ ...message, type: 'wrong' });
  send(null);
  assert.equal(popup.closed, false);
  send(message);
  send({ ...message, credential: 'another' });
  assert.deepEqual(await result, { credential: message.credential });
  assert.equal(popup.closed, true);
  assert.equal(callbacks.size, 0);
});

test('取消、关闭窗口、页面退出和拦截弹窗时释放监听，上一轮回调不能用于下一轮', async () => {
  const previous = browser();
  previous.controller.abort();
  previous.send(previous.message);
  assert.deepEqual(await previous.result, { error: 'cancelled' });
  assert.equal(previous.popup.closed, true);
  assert.equal(previous.callbacks.size, 0);
  const current = browser();
  current.send(previous.message);
  assert.equal(current.popup.closed, false);
  current.send({ type: 'codaomni-auth', state: current.message.state, error: 'cancelled' });
  assert.deepEqual(await current.result, { error: 'cancelled' });
  const closed = browser();
  closed.popup.close();
  closed.callbacks.get('interval')?.(null);
  assert.deepEqual(await closed.result, { error: 'cancelled' });
  const leaving = browser();
  leaving.callbacks.get('pagehide')?.(null);
  assert.deepEqual(await leaving.result, { error: 'cancelled' });
  assert.deepEqual(await browser(true).result, { error: 'blocked' });
});

test('后台暂停计时器后迟到的授权无效', async (context) => {
  const { result, send, message, callbacks } = browser();
  const afterDeadline = Date.now() + 300_001;
  context.mock.method(Date, 'now', () => afterDeadline);
  send(message);
  assert.deepEqual(await result, { error: 'expired' });
  assert.equal(callbacks.size, 0);
});

test('凭据必须是无控制字符的非空文本，UTF-8 字节数不得超过 8192，拒绝混合回调', async () => {
  const invalid = [null, 1, '', ' ', 'value\nother', 'a\u007Fb', 'a\u0085b', 'x'.repeat(8193), '测'.repeat(2731)];
  for (const credential of invalid) {
    const { result, send, message } = browser();
    send({ ...message, credential });
    assert.deepEqual(await result, { error: 'invalid' });
  }
  const ambiguous = browser();
  ambiguous.send({ ...ambiguous.message, error: 'cancelled' });
  assert.deepEqual(await ambiguous.result, { error: 'invalid' });
  const boundary = browser();
  const credential = '测'.repeat(2730) + '+=';
  boundary.send({ ...boundary.message, credential });
  assert.deepEqual(await boundary.result, { credential });
});

test('只有请求时的同一插件可验证原样凭据，取消或会话变化时不提交', async () => {
  const source = { id: 'source', pluginId: 'plugin' };
  const initial: SourceAuthState = {
    sourceId: source.id,
    pluginId: source.pluginId,
    webLoginAuthorizeUrl: endpoint,
    enabled: true,
    supported: true,
    loggedIn: false,
    qr: false,
    sms: false,
    cookie: true,
    qrChannels: [],
    hasLibrary: true,
    hasLogout: true,
    profile: null,
    membership: null,
  };
  const submitted: string[][] = [];
  const session = browser();
  session.send(session.message);
  const grant = await session.result;
  assert.ok('credential' in grant);
  const bind = (state: SourceAuthState) =>
    bindWebAuthorization(
      {
        getAuthState: async () => state,
        cookieLogin: async (id, credential) => {
          submitted.push([id, credential]);
          return { ok: true, loggedIn: true };
        },
      },
      source,
      endpoint,
      grant.credential,
      session.controller.signal
    );
  for (const patch of [
    { pluginId: 'changed' },
    { sourceId: 'changed' },
    { webLoginAuthorizeUrl: 'https://other.invalid' },
    { enabled: false },
    { supported: false },
    { loggedIn: true },
  ]) {
    assert.equal(await bind({ ...initial, ...patch }), null);
  }
  assert.equal(submitted.length, 0);
  assert.equal((await bind(initial))?.loggedIn, true);
  const pending = bind(initial);
  session.controller.abort();
  await assert.rejects(pending, { name: 'AbortError' });
  assert.deepEqual(submitted, [[source.id, session.message.credential]]);
});
