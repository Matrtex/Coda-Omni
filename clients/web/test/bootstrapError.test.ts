// 验证 Web 端插件目录错误脱敏映射：绝不向界面直接透出内网地址或底层异常信息。

import assert from 'node:assert/strict';
import test from 'node:test';
import { formatBootstrapError, type BootstrapErrorLike } from '../src/services/bridge/bootstrapError.js';

const base: BootstrapErrorLike = {};

test('formatBootstrapError 对 SSRF 与本地开发源错误脱敏并给出恢复引导', () => {
  const blocked = formatBootstrapError({
    ...base,
    discoveryMode: 'custom',
    repoUrl: 'http://127.0.0.1:47900/catalog.json',
    errorCode: 'local_repo_blocked',
    error: 'SSRF blocked http://127.0.0.1:47900/catalog.json',
  });
  assert.ok(blocked);
  assert.match(blocked, /恢复默认社区源/);
  assert.doesNotMatch(blocked, /127\.0\.0\.1|47900/);

  const rawPrivate = formatBootstrapError({
    ...base,
    discoveryMode: 'custom',
    repoUrl: 'http://192.168.1.20:8080/catalog.json',
    error: 'connect ECONNREFUSED 192.168.1.20:8080',
  });
  assert.ok(rawPrivate);
  assert.match(rawPrivate, /本地或内网地址/);
  assert.doesNotMatch(rawPrivate, /192\.168\.1\.20/);

  const customErr = formatBootstrapError({
    ...base,
    discoveryMode: 'custom',
    repoUrl: 'https://hub.example.test/catalog.json',
    errorCode: 'custom_repo_failed',
    error: 'HTTP 502',
  });
  assert.ok(customErr);
  assert.match(customErr, /自定义插件源暂不可用/);

  const communityErr = formatBootstrapError({
    ...base,
    discoveryMode: 'community',
    error: 'timeout',
  });
  assert.ok(communityErr);
  assert.match(communityErr, /社区扩展目录/);

  assert.equal(formatBootstrapError({ ...base }), null);
});
