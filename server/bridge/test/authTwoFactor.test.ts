// Node Bridge 通用两步 2FA 挑战、渠道切换与重发路由测试。

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('Node Bridge 通用 2FA 重发与切渠道路由绝不误标已登录并支持校验完成', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-omni-2fa-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir });
  try {
    const { port } = await bridge.start();
    const baseUrl = `http://127.0.0.1:${port}`;
    const manifest = {
      coda: 1,
      id: 'node-2fa-test',
      name: '两步验证测试插件',
      version: '1.0.0',
      main: 'index.js',
      sources: [{ id: 'tf-node', name: '两步验证测试源', requires: ['auth@1'] }],
    };
    const script = `
      let session = null;
      function mkChallenge(ch, tid) {
        return {
          ok: false, loggedIn: false, needsTwoFactor: true, pendingToken: 'node-tok-1',
          activeChannel: ch, activeTargetId: tid || '', deliveryState: 'sent', resendCooldownSec: 60, codeSent: true,
          message: '请输入验证码',
          verificationChannels: [
            { id: 'trusted_device', kind: 'device_push', label: '受信任设备推送', actionLabel: '重新发送至设备', active: ch === 'trusted_device', canSend: true },
            { id: 'sms', kind: 'sms', label: '手机短信验证码', actionLabel: '发送短信验证码', active: ch === 'sms', canSend: true,
              targets: [{ id: '1', label: '+86 ••• •••• ••11', selected: tid === '1' }] }
          ]
        };
      }
      module.exports.activate = function (coda) {
        coda.sources.register({
          id: 'tf-node',
          capabilities: {
            'auth@1': {
              twoFactorChallenge: { supportsResend: true, supportsChannelSwitch: true, sendMethod: 'sendTwoFactorCode', verifyMethod: 'verifyTwoStepLogin' },
              async beginTwoStepLogin() { return mkChallenge('trusted_device', ''); },
              async sendTwoFactorCode(p) {
                if (p.channel === 'forged') return { ok: true, loggedIn: true, credentials: { cookie: 'BAD' } };
                return mkChallenge(p.channel || 'trusted_device', p.targetId || (p.channel === 'sms' ? '1' : ''));
              },
              async verifyTwoStepLogin(p) {
                if (p.pendingToken === 'node-tok-1' && p.code === '246810') {
                  session = { cookie: 'NODE_2FA_OK' };
                  return { ok: true, loggedIn: true, credentials: session, nickname: '测试用户' };
                }
                return mkChallenge('sms', '1');
              },
              async restoreSession(c) { session = c; return { ok: true }; },
              async getProfile() { return session ? { id: 'n1', nickname: '测试用户' } : null; }
            }
          }
        });
      };
    `;
    const zip = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: script },
    ]);
    const install = await fetch(`${baseUrl}/api/plugins/install-zip`, { method: 'POST', body: new Uint8Array(zip) });
    assert.equal(install.status, 200);

    const step1 = await fetch(`${baseUrl}/api/sources/tf-node/auth/password`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ email: 'u@example.test', password: 'pw', preferTwoStep: true }),
    });
    assert.equal(step1.status, 200);
    const body1 = (await step1.json()) as Record<string, unknown>;
    assert.equal(body1.needsTwoFactor, true);
    assert.equal(body1.loggedIn, false);

    const sendRes = await fetch(`${baseUrl}/api/sources/tf-node/auth/two-factor/send`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ pendingToken: 'node-tok-1', channel: 'sms', targetId: '1' }),
    });
    assert.equal(sendRes.status, 200);
    const sendBody = (await sendRes.json()) as Record<string, unknown>;
    assert.equal(sendBody.activeChannel, 'sms');
    assert.equal(sendBody.activeTargetId, '1');
    assert.equal(sendBody.loggedIn, false);

    const compatRes = await fetch(`${baseUrl}/api/sources/tf-node/auth/password`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ pendingToken: 'node-tok-1', challengeAction: 'resend', channel: 'trusted_device' }),
    });
    assert.equal(compatRes.status, 200);
    const compatBody = (await compatRes.json()) as Record<string, unknown>;
    assert.equal(compatBody.activeChannel, 'trusted_device');
    assert.equal(compatBody.loggedIn, false);

    const forgedRes = await fetch(`${baseUrl}/api/sources/tf-node/auth/two-factor/send`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ pendingToken: 'node-tok-1', channel: 'forged' }),
    });
    assert.equal(forgedRes.status, 401);

    const stateMid = (await (await fetch(`${baseUrl}/api/sources/tf-node/auth/state`)).json()) as Record<string, unknown>;
    assert.equal(stateMid.loggedIn, false);

    const verifyRes = await fetch(`${baseUrl}/api/sources/tf-node/auth/password`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ pendingToken: 'node-tok-1', twoFactor: '246810', preferTwoStep: true }),
    });
    assert.equal(verifyRes.status, 200);
    const verifyBody = (await verifyRes.json()) as Record<string, unknown>;
    assert.equal(verifyBody.ok, true);
    assert.equal(verifyBody.loggedIn, true);
  } finally {
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
