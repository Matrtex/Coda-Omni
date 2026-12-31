// 用受控的沙盒调用与分段请求验证切号期间不会误发评论。
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { once } from 'node:events';
import { createZipBuffer } from '../src/installer/zip.js';
import { LoginRequired, NodeAuthSessionStore, SessionConflict } from '../src/routes/authSessions.js';
import { createBridgeServer } from '../src/server.js';

function gate() {
  let open!: () => void;
  const ready = new Promise<void>((resolve) => { open = resolve; });
  return { open, ready };
}

async function fixture(t: test.TestContext) {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-comment-order-'));
  const bridge = await createBridgeServer({ port: 0, dataDir });
  const { port } = await bridge.start();
  const base = 'http://127.0.0.1:' + port;
  const url = base + '/api/tracks/demo/song/comments';
  const account = base + '/api/sources/demo/auth/';
  const headers = { 'content-type': 'application/json' };
  const post = (endpoint: string, body: unknown) =>
    fetch(endpoint, { method: 'POST', headers, body: JSON.stringify(body) });
  const login = (cookie: string) => post(account + 'cookie', { cookie });
  const comment = (content = '新评论') => post(url, { content });
  const state = async () => (await (await fetch(account + 'state')).json()) as { loggedIn: boolean };
  const entered = gate();
  const release = gate();
  const writes: string[] = [];
  const restores: string[] = [];
  t.after(async () => {
    release.open();
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  });
  const manifest = {
    coda: 1, id: 'demo', name: '模拟评论源', version: '1.0.0', main: 'index.js',
    sources: [{ id: 'demo', name: '模拟评论源', requires: ['auth@1', 'comments@1'] }],
  };
  const script = `
    module.exports.activate = coda => {
      let owner, hooks;
      coda.sources.register({ id: 'demo', capabilities: {
        'auth@1': {
          configure(value) { hooks = value; },
          restoreSession({cookie}) {
            owner = cookie;
            hooks.restores.push(cookie);
            return cookie !== 'denied';
          },
          async getProfile() {
            if (owner === 'A' && hooks.profile === 'revoked') return { status: 401 };
            if (owner === 'no-profile') {
              if (hooks.profile === 'revoked') throw { status: 401 };
              if (hooks.profile === 'offline') throw new Error('临时网络异常');
              return null;
            }
            if (owner === 'expired') return { code: 'session_expired' };
            const nickname = owner;
            if (nickname === 'B') {
              hooks.entered.open();
              await hooks.release.ready;
            }
            return { nickname };
          },
          logout() { owner = null; }
        },
        'comments@1': {
          async postComment({content}) {
            hooks.attempts.push(content);
            if (content === 'resolve') return { ok: false, code: 'account_changed' };
            if (content === 'conflict') throw { code: 'account_changed' };
            if (content === 'revoked') return { ok: false, code: 'login_required' };
            if (content === 'offline') throw new Error('临时网络异常');
            if (content === 'hold' || content === 'late-revoked' || content === 'late-login') {
              hooks.entered.open();
              await hooks.release.ready;
            }
            if (content === 'late-login') return { ok: false, code: 'login_required' };
            if (content === 'late-revoked') throw { code: 'session_revoked' };
            hooks.writes.push(owner);
            if (content === 'receipt') return { ok: false, code: 'account_changed' };
            return { id: 'posted', content, user: {nickname: owner} };
          }
        }
      }});
    };
  `;
  const zip = createZipBuffer([
    { name: 'plugin.json', data: JSON.stringify(manifest) },
    { name: 'index.js', data: script },
  ]);
  const install = await fetch(base + '/api/plugins/install-zip', { method: 'POST', body: new Uint8Array(zip) });
  assert.equal(install.status, 200);
  const hooks = { entered, release, writes, restores, profile: '', attempts: [] as string[] };
  await bridge.pluginManager.invokeCapability('demo', 'auth@1', 'configure', [hooks]);
  assert.equal((await login('A')).status, 200);
  return { state, hooks, ...hooks, dataDir, account, url, headers, post, bridge, login, comment };
}

test('切号已修改插件但尚未提交资料时，发评返回冲突且零写入', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  const switching = f.login('B');
  await f.entered.ready;
  const response = await f.comment();
  f.release.open();
  assert.equal((await switching).status, 200);
  assert.equal(response.status, 409);
  assert.equal((await response.json() as { code: string }).code, 'account_changed');
  assert.deepEqual(f.writes, []);
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['B']);
});

test('并发登录的资料反序就绪也按来源顺序提交，最终写入账号与资料一致', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  const first = f.login('B');
  await f.entered.ready;
  const arrived = once(f.bridge.server, 'request');
  const last = f.login('C');
  const [req] = await arrived;
  if (!req.readableEnded) await once(req, 'end');
  await new Promise<void>((resolve) => setImmediate(resolve));
  const beforeRelease = [...f.restores];
  f.release.open();
  assert.equal((await first).status, 200);
  assert.equal((await last).status, 200);
  assert.deepEqual(beforeRelease, ['A', 'B']);
  const state = await (await fetch(f.account + 'state')).json() as { profile: { nickname: string } };
  assert.equal(state.profile.nickname, 'C');
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['C']);
});

test('评论请求体读取期间换号，即使切回同一账号也不执行旧写入', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  const arrived = once(f.bridge.server, 'request');
  const request = http.request(f.url, { method: 'POST', headers: f.headers });
  const response = once(request, 'response');
  request.write('{"content":');
  await arrived;
  assert.equal((await f.login('C')).status, 200);
  assert.equal((await f.login('A')).status, 200);
  request.end('"旧草稿"}');
  const [res] = await response;
  res.resume();
  assert.equal(res.statusCode, 409);
  assert.deepEqual(f.writes, []);
});

test('恢复被拒绝后不能沿用旧会话，通用调用也不能直接改账号', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.login('denied')).status, 401);
  assert.equal((await f.comment()).status, 401);
  const raw = { capability: 'auth@1', method: 'restoreSession', args: [{ cookie: 'other' }] };
  assert.equal((await f.post(f.account.replace('/auth/', '/invoke'), raw)).status, 403);
  assert.deepEqual(f.writes, []);
});

test('插件写入已排入微任务但调用前换号，最后一次复核阻止写入', async (t) => {
  const f = await fixture(t);
  const manager = f.bridge.pluginManager;
  const store = new NodeAuthSessionStore(f.dataDir, manager);
  await store.restoreAll();
  const publish = store.prepareComment('demo')!;
  const calls = t.mock.method(manager, 'invokeCapability');
  const pending = publish({ trackId: 'song', content: '旧草稿' });
  await Promise.resolve();
  assert.equal(calls.mock.calls[0]?.arguments[2], 'postComment');
  const switching = store.change('demo', async (session) => {
    session.invalidate();
    const creds = { cookie: 'C' };
    await session.invoke('restoreSession', creds);
    session.commit(creds, null, null);
  });
  await assert.rejects(pending, SessionConflict);
  await switching;
  assert.deepEqual(f.writes, []);
  assert.deepEqual(f.restores, ['A', 'A', 'C']);
});

test('退出等待已经开始的发评，排队但尚未执行的发评失效', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  const first = f.comment('hold');
  await f.entered.ready;
  const arrived = once(f.bridge.server, 'request');
  const second = f.comment();
  const [req] = await arrived;
  if (!req.readableEnded) await once(req, 'end');
  const logoutArrived = once(f.bridge.server, 'request');
  const logout = f.post(f.account + 'logout', {});
  await logoutArrived;
  await new Promise<void>((resolve) => setImmediate(resolve));
  f.release.open();
  assert.equal((await first).status, 200);
  assert.equal((await second).status, 409);
  assert.equal((await logout).status, 200);
  assert.equal((await f.comment()).status, 401);
  assert.deepEqual(f.writes, ['A']);
});

test('同名插件重新加载后不能沿用旧实例的登录确认', async (t) => {
  const f = await fixture(t);
  const manager = f.bridge.pluginManager;
  await manager.setPluginMode('demo', 'disabled');
  await manager.setPluginMode('demo', 'enabled');
  await manager.invokeCapability('demo', 'auth@1', 'configure', [f.hooks]);
  assert.equal((await f.comment()).status, 401);
  assert.deepEqual(f.writes, []);
  assert.equal((await f.login('C')).status, 200);
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['C']);
});

test('切号后账号无法落盘时，不准使用旧记录或未提交的新账号写入', async (t) => {
  const f = await fixture(t);
  const file = path.join(f.dataDir, 'auth-sessions.json');
  fs.renameSync(file, file + '.original');
  fs.mkdirSync(file);
  assert.equal((await f.login('C')).status, 409);
  assert.deepEqual(f.restores, ['A', 'C']);
  assert.equal((await f.comment()).status, 401);
  assert.deepEqual(f.writes, []);
});

function shortenCommentTimeout(t: test.TestContext, f: Awaited<ReturnType<typeof fixture>>, ms = 20) {
  const manager = f.bridge.pluginManager;
  const invoke = manager.invokeCapability.bind(manager);
  t.mock.method(manager, 'invokeCapability', (...args: Parameters<typeof invoke>) => {
    if (args[2] === 'postComment') args[4] = ms;
    return invoke(...args);
  });
}

test('发评超时但插件仍在执行时，拒绝换号和后续发评，直到底层任务结束', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  shortenCommentTimeout(t, f);
  const first = f.comment('hold');
  await f.entered.ready;
  assert.equal((await first).status, 502);
  assert.equal((await f.login('C')).status, 409);
  assert.equal((await f.comment()).status, 409);
  assert.deepEqual(f.restores, ['A']);
  assert.deepEqual(f.writes, []);
  f.release.open();
  assert.equal((await f.state()).loggedIn, true);
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['A', 'A']);
  assert.deepEqual(f.attempts, ['hold', '新评论']);
});

test('插件在解析曲目标识时报告切号，返回 409 且未发送', async (t) => {
  const f = await fixture(t);
  const response = await f.comment('resolve');
  assert.equal(response.status, 409);
  assert.equal((await response.json() as { code: string }).code, 'account_changed');
  assert.deepEqual(f.attempts, ['resolve']);
  assert.deepEqual(f.writes, []);
});

test('插件已发送后等待回执时报告切号，返回 409 提示结果待确认且不重试', async (t) => {
  const f = await fixture(t);
  const response = await f.comment('receipt');
  assert.equal(response.status, 409);
  const body = await response.json() as { ok: boolean; code: string; error: string };
  assert.equal(body.ok, false);
  assert.equal(body.code, 'account_changed');
  assert.match(body.error, /发表结果待确认/);
  assert.doesNotMatch(body.error, /未发送|已成功/);
  assert.deepEqual(f.attempts, ['receipt']);
  assert.deepEqual(f.writes, ['A']);
});

test('发评明确撤权才失效当前确认态，切号异常和临时网络错误保留会话', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.comment('conflict')).status, 409);
  assert.equal((await f.comment('offline')).status, 502);
  assert.equal((await f.state()).loggedIn, true);
  assert.equal((await f.comment('revoked')).status, 401);
  assert.equal((await f.state()).loggedIn, false);
  assert.equal((await f.comment()).status, 401);
  assert.deepEqual(f.attempts, ['conflict', 'offline', 'revoked']);
  assert.deepEqual(f.writes, []);
});

test('资料暂缺和网络故障不影响确认态，资料核验明确返回 401 后停止发评', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.login('no-profile')).status, 200);
  assert.equal((await f.state()).loggedIn, true);
  f.hooks.profile = 'offline';
  assert.equal((await f.state()).loggedIn, true);
  f.hooks.profile = 'revoked';
  assert.equal((await f.state()).loggedIn, false);
  assert.equal((await f.comment()).status, 401);
  const restarted = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
  await restarted.restoreAll();
  assert.equal(restarted.get('demo'), undefined);
  assert.deepEqual(f.restores, ['A', 'no-profile']);
  assert.equal((await f.login('expired')).status, 401);
  assert.equal((await f.state()).loggedIn, false);
  assert.deepEqual(f.attempts, []);
});

test('旧代次的撤权回执不会撤销新账号的确认态', { timeout: 5000 }, async (t) => {
  const f = await fixture(t);
  const calls = t.mock.method(f.bridge.pluginManager, 'invokeCapability');
  const stale = f.comment('late-revoked');
  await f.entered.ready;
  const arrived = once(f.bridge.server, 'request');
  const next = f.login('C');
  const [req] = await arrived;
  if (!req.readableEnded) await once(req, 'end');
  await new Promise<void>((resolve) => setImmediate(resolve));
  f.release.open();
  assert.equal((await stale).status, 409);
  assert.equal((await next).status, 200);
  // 直接验证在新账号完成提交之后，旧调用持有的撤权处理器已无权删除新账号。
  const oldGuard = calls.mock.calls.find((call) => call.arguments[2] === 'postComment')?.arguments[5];
  assert.ok(oldGuard?.settled);
  assert.throws(() => oldGuard.settled!({ code: 'login_required' }), SessionConflict);
  const restarted = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
  await restarted.restoreAll();
  assert.equal(restarted.get('demo')?.credentials.cookie, 'C');
  assert.equal((await f.state()).loggedIn, true);
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['C']);
});

test('撤权后同库和新实例均不恢复旧账号，重新登录后可恢复新账号并发评', async (t) => {
  const f = await fixture(t);
  const manager = f.bridge.pluginManager;
  const store = new NodeAuthSessionStore(f.dataDir, manager);
  await store.restoreAll();
  assert.ok(store.get('demo'));
  const post = (session: NodeAuthSessionStore, content: string) =>
    session.prepareComment('demo')!({ trackId: 'song', content });
  await assert.rejects(post(store, 'revoked'), LoginRequired);
  const reload = async () => {
    await manager.setPluginMode('demo', 'disabled');
    await manager.setPluginMode('demo', 'enabled');
    await manager.invokeCapability('demo', 'auth@1', 'configure', [f.hooks]);
    return new NodeAuthSessionStore(f.dataDir, manager);
  };
  const calls = t.mock.method(manager, 'invokeCapability');
  const verifyRevoked = async (session: NodeAuthSessionStore) => {
    calls.mock.resetCalls();
    await session.restoreAll();
    assert.equal(session.get('demo'), undefined);
    await assert.rejects(post(session, '旧草稿'), LoginRequired);
    assert.equal(calls.mock.callCount(), 0);
  };
  await verifyRevoked(store);
  const fresh = await reload();
  await verifyRevoked(fresh);
  await fresh.change('demo', async (session) => {
    const creds = { cookie: 'C' };
    await session.invoke('restoreSession', creds);
    session.commit(creds, null, null);
  });
  const restarted = await reload();
  await restarted.restoreAll();
  assert.equal(restarted.get('demo')?.credentials.cookie, 'C');
  await post(restarted, '新账号');
  assert.deepEqual(f.restores, ['A', 'A', 'C', 'C']);
  assert.deepEqual(f.writes, ['C']);
});

for (const content of ['late-login', 'late-revoked']) {
  test('发评超时后处理底层撤权回执并永久移除旧会话 ' + content, { timeout: 5000 }, async (t) => {
    const f = await fixture(t);
    shortenCommentTimeout(t, f);
    const pending = f.comment(content);
    await f.entered.ready;
    assert.equal((await pending).status, 502);
    assert.equal((await f.state()).loggedIn, true);
    assert.equal((await f.login('C')).status, 409);
    f.release.open();
    await new Promise<void>((resolve) => setImmediate(resolve));
    assert.equal((await f.state()).loggedIn, false);
    assert.equal((await f.comment()).status, 401);
    const restarted = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
    await restarted.restoreAll();
    assert.equal(restarted.get('demo'), undefined);
    assert.deepEqual(f.restores, ['A']);
    assert.deepEqual(f.attempts, [content]);
    assert.deepEqual(f.writes, []);
    assert.equal((await f.login('C')).status, 200);
    assert.equal((await f.comment()).status, 200);
    assert.deepEqual(f.writes, ['C']);
  });
}

for (const content of ['late-login', 'late-revoked']) {
  test('超时前排队的登录因忙被拒，仍处理原账号的迟到撤权 ' + content, { timeout: 5000 }, async (t) => {
    const f = await fixture(t);
    shortenCommentTimeout(t, f, 200);
    const pending = f.comment(content);
    await f.entered.ready;
    const arrived = once(f.bridge.server, 'request');
    const switching = f.login('B');
    const [req] = await arrived;
    if (!req.readableEnded) await once(req, 'end');
    await new Promise<void>((resolve) => setImmediate(resolve));
    assert.equal((await pending).status, 502);
    assert.equal((await switching).status, 409);
    assert.deepEqual(f.restores, ['A']);
    f.release.open();
    await new Promise<void>((resolve) => setImmediate(resolve));
    assert.equal((await f.state()).loggedIn, false);
    assert.equal((await f.comment()).status, 401);
    const restarted = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
    await restarted.restoreAll();
    assert.equal(restarted.get('demo'), undefined);
    assert.deepEqual(f.restores, ['A']);
    assert.deepEqual(f.attempts, [content]);
    assert.deepEqual(f.writes, []);
  });
}

test('同凭据重登时资料返回 401，旧记录不得在恢复时复活', async (t) => {
  const f = await fixture(t);
  f.hooks.profile = 'revoked';
  assert.equal((await f.login('A')).status, 401);
  const restarted = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
  await restarted.restoreAll();
  assert.equal(restarted.get('demo'), undefined);
  assert.deepEqual(f.restores, ['A', 'A']);
  assert.equal((await f.comment()).status, 401);
  assert.deepEqual(f.attempts, []);
  assert.equal((await f.login('C')).status, 200);
  assert.equal((await f.comment()).status, 200);
  assert.deepEqual(f.writes, ['C']);
});

test('不同凭据的资料核验失败不删除旧账号的持久记录', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.login('expired')).status, 401);
  const store = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
  await store.restoreAll();
  assert.equal(store.get('demo')?.credentials.cookie, 'A');
});

for (const blockMarker of [false, true]) {
  test('撤权写入失败后旧文件不能直接恢复，重新登录可解除限制，标记文件受阻 ' + blockMarker, async (t) => {
    const f = await fixture(t);
    const file = path.join(f.dataDir, 'auth-sessions.json');
    const stale = file + '.old';
    const marker = path.join(f.dataDir, 'auth-pending-logouts.json');
    fs.renameSync(file, stale);
    fs.mkdirSync(file);
    if (blockMarker) fs.mkdirSync(marker);
    assert.equal((await f.comment('revoked')).status, 401);
    fs.rmdirSync(file);
    if (blockMarker) fs.rmdirSync(marker);
    else assert.deepEqual(JSON.parse(fs.readFileSync(marker, 'utf8')), ['demo']);
    fs.renameSync(stale, file);
    const reopened = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
    await reopened.restoreAll();
    assert.equal(reopened.get('demo'), undefined);
    assert.deepEqual(f.restores, ['A']);
    assert.equal((await f.comment()).status, 401);
    assert.equal((await f.login('C')).status, 200);
    const fresh = new NodeAuthSessionStore(f.dataDir, f.bridge.pluginManager);
    await fresh.restoreAll();
    assert.equal(fresh.get('demo')?.credentials.cookie, 'C');
    assert.deepEqual(f.restores, ['A', 'C', 'C']);
  });
}
