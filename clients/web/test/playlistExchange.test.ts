// Web 端歌单 JSON 导出文件名清洗与跨端统一协议集成单测。

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  decodePlaylistExchange,
  encodeAllPlaylistsExchange,
  encodeSinglePlaylistExchange,
  getSongKey,
  mergeLocalPlaylists,
} from '@coda-omni/core';
import { buildPlaylistJsonFilename } from '../src/services/playlistFile.js';

function resolveFixturesDir(): string {
  let dir = path.dirname(fileURLToPath(import.meta.url));
  while (dir !== path.dirname(dir)) {
    const candidate = path.join(dir, 'core', 'fixtures', 'playlist-exchange');
    if (fs.existsSync(candidate)) return candidate;
    dir = path.dirname(dir);
  }
  throw new Error('未找到 core/fixtures/playlist-exchange');
}

const FIXTURES_DIR = resolveFixturesDir();

test('Web 歌单文件名清洗剥离非法路径字符并保留安全后缀', () => {
  assert.equal(buildPlaylistJsonFilename('夜航 / 混排:歌单*'), '夜航 _ 混排_歌单_.json');
  assert.equal(buildPlaylistJsonFilename('   '), 'coda-playlist.json');
});

test('Web 端可无损读写统一 v1 单歌单与全部歌单并兼容旧格式冲突合并', () => {
  const v1Single = fs.readFileSync(path.join(FIXTURES_DIR, 'v1-single-mixed.json'), 'utf-8');
  const legacyWeb = fs.readFileSync(path.join(FIXTURES_DIR, 'legacy-web-local-playlists.json'), 'utf-8');
  const base = decodePlaylistExchange(v1Single);
  const incoming = decodePlaylistExchange(legacyWeb);
  const merged = mergeLocalPlaylists(base, incoming, 1735349000000);

  assert.equal(merged.playlists.length, 1);
  assert.equal(merged.playlists[0]!.title, '夜航混合歌单');
  assert.deepEqual(
    merged.playlists[0]!.songs.map((s) => getSongKey(s)),
    ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7', 'source-delta:3003']
  );

  const singleJson = encodeSinglePlaylistExchange(merged.playlists[0]!, 1735349000000);
  assert.equal(JSON.parse(singleJson).kind, 'playlist');
  const allJson = encodeAllPlaylistsExchange(merged.playlists, 1735349000000);
  assert.equal(JSON.parse(allJson).kind, 'playlists');
  assert.deepEqual(decodePlaylistExchange(allJson), decodePlaylistExchange(singleJson));
});
