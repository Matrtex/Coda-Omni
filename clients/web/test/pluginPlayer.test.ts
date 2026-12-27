// 检查订阅播放器绑定到当前音源，拒绝曲目注入的地址、凭据与跨来源跳转。

import test from 'node:test';
import assert from 'node:assert/strict';
import type { PluginManifest } from '@coda-omni/core';
import { pluginPlayerLinks } from '../src/services/pluginPlayer.js';

const host = 'https://host.example';
const path = '/region/album/123?track=456';
const embedOrigin = 'https://embed.example';
const openOrigin = 'https://catalog.example';

function manifest(frame = embedOrigin, site = openOrigin): PluginManifest {
  return {
    coda: 1,
    id: 'demo',
    name: '示例',
    version: '1.0.0',
    main: 'main.js',
    permissions: ['ui.web'],
    hosts: ['embed.example', 'catalog.example', 'host.example', '127.0.0.1', 'localhost'],
    sources: [{
      id: 'songs',
      name: '示例',
      requires: ['playback.audio@1'],
      profile: { qualities: [], playback: { webPlayer: { embedOrigin: frame, openOrigin: site } } },
    }],
  };
}

test('平台播放器的内嵌和独立页面共用曲目路径，无需试听地址', () => {
  assert.deepEqual(pluginPlayerLinks(manifest(), 'songs', path, host), {
    embed: embedOrigin + path, open: openOrigin + path, host: 'embed.example', site: 'catalog.example',
  });
  assert.ok(pluginPlayerLinks(manifest(), 'songs', '/region/song/42', host));
  assert.equal(pluginPlayerLinks(manifest(), 'other', path, host), null);
  assert.equal(pluginPlayerLinks({ ...manifest(), permissions: ['net'] }, 'songs', path, host), null);
  assert.equal(pluginPlayerLinks({ ...manifest(), hosts: ['*.example'] }, 'songs', path, host), null);
});

test('拒绝宿主自身、未声明站点、凭据、非 HTTPS、路径和端口', () => {
  for (const origin of [
    host, 'https://elsewhere.example', 'http://embed.example', 'https://user@embed.example',
    'https://127.0.0.1', 'https://localhost', embedOrigin + ':444', embedOrigin + '/path', embedOrigin + '#key',
  ]) {
    assert.equal(pluginPlayerLinks(manifest(origin), 'songs', path, host), null);
    assert.equal(pluginPlayerLinks(manifest(embedOrigin, origin), 'songs', path, host), null);
  }
});

test('曲目路径只接受目录标识，拒绝协议、跳转、路径穿越和额外参数', () => {
  for (const value of [
    undefined, {}, '//host.example', '/a/../b', '/a/%2e%2e/b', '/a\\b', 'https://embed.example/song',
    '/song#id', '/song?token=secret', path + '&key=23', '/song/' + 'x'.repeat(512),
  ]) {
    assert.equal(pluginPlayerLinks(manifest(), 'songs', value, host), null);
  }
});
