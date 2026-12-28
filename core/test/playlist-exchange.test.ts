// 全端统一版本化歌单 JSON 编解码、共享样例兼容性、冲突合并与安全清洗单元测试。

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  PLAYLIST_EXCHANGE_SCHEMA,
  PLAYLIST_EXCHANGE_VERSION,
  decodePlaylistExchange,
  encodeAllPlaylistsExchange,
  encodeSinglePlaylistExchange,
  getSongKey,
  mergeLocalPlaylists,
  moveListItem,
} from '../src/index.js';

function resolveFixturesDir(): string {
  let dir = path.dirname(fileURLToPath(import.meta.url));
  while (dir !== path.dirname(dir)) {
    const candidate = path.join(dir, 'fixtures', 'playlist-exchange');
    if (fs.existsSync(candidate)) return candidate;
    dir = path.dirname(dir);
  }
  throw new Error('未找到 core/fixtures/playlist-exchange');
}

const FIXTURES_DIR = resolveFixturesDir();

function readFixture(name: string): string {
  return fs.readFileSync(path.join(FIXTURES_DIR, name), 'utf-8');
}

test('统一 v1 单歌单与全部歌单样例往返保持混合来源顺序且无凭据或音频字段', () => {
  const singleDecoded = decodePlaylistExchange(readFixture('v1-single-mixed.json'));
  assert.equal(singleDecoded.length, 1);
  assert.equal(singleDecoded[0]!.id, 'pl-mixed-001');
  assert.deepEqual(
    singleDecoded[0]!.songs.map((s) => getSongKey(s)),
    ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7']
  );

  const reEncodedSingle = encodeSinglePlaylistExchange(singleDecoded[0]!, 1735344000000);
  const parsedEnvelope = JSON.parse(reEncodedSingle) as Record<string, unknown>;
  assert.equal(parsedEnvelope.schema, PLAYLIST_EXCHANGE_SCHEMA);
  assert.equal(parsedEnvelope.schemaVersion, PLAYLIST_EXCHANGE_VERSION);
  assert.equal(parsedEnvelope.kind, 'playlist');
  assert.deepEqual(
    decodePlaylistExchange(reEncodedSingle)[0]!.songs.map((s) => getSongKey(s)),
    ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7']
  );

  const allDecoded = decodePlaylistExchange(readFixture('v1-all-playlists.json'));
  assert.equal(allDecoded.length, 2);
  assert.equal(allDecoded[1]!.songs.length, 0);
  const reEncodedAll = encodeAllPlaylistsExchange(allDecoded, 1735344500000);
  assert.equal(JSON.parse(reEncodedAll).kind, 'playlists');
  assert.equal(decodePlaylistExchange(reEncodedAll).length, 2);
});

test('兼容旧 WPF、Web localPlaylists 与 Android 无信封数组，并按规则冲突合并与安全清洗', () => {
  const base = decodePlaylistExchange(readFixture('v1-single-mixed.json'));
  const wpf = decodePlaylistExchange(readFixture('legacy-wpf-playlists.json'));
  const web = decodePlaylistExchange(readFixture('legacy-web-local-playlists.json'));
  const androidLegacy = decodePlaylistExchange(readFixture('legacy-android-array.json'));

  // WPF 中的云端歌单被跳过，仅保留本地自建歌单
  assert.equal(wpf.length, 1);
  assert.equal(wpf[0]!.title, '夜航混合歌单');

  // Web 样例里的凭据、音频 Base64、stream url 与本地路径在导入和再导出中均被彻底剥离
  const webExported = encodeAllPlaylistsExchange(web, 1735345000000);
  for (const forbidden of ['SESSION=secret', 'SUQzAwAAAA==', 'should-be-removed', 'tok-123', 'ticket=', 'private.flac', 'stream.mp3']) {
    assert.ok(!webExported.includes(forbidden), `导出文本不应包含敏感片段: ${forbidden}`);
  }
  assert.equal(web[0]!.songs[0]!.data?.mid, 'alpha-mid-1001');

  // 合并顺序：基线 + WPF + Web + Android 旧数组
  const merged = mergeLocalPlaylists(base, [...wpf, ...web, ...androidLegacy], 1735346000000);
  assert.equal(merged.playlists.length, 2);
  const main = merged.playlists[0]!;
  // 冲突合并保留原标题与原曲目顺序，按原序追加去重后的新曲目
  assert.equal(main.id, 'pl-mixed-001');
  assert.equal(main.title, '夜航混合歌单');
  assert.deepEqual(
    main.songs.map((s) => getSongKey(s)),
    ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7', 'local:win-local-9', 'source-delta:3003']
  );

  // 幂等性：再次合并相同来源零增量
  const again = mergeLocalPlaylists(merged.playlists, [...wpf, ...web, ...androidLegacy], 1735347000000);
  assert.equal(again.addedPlaylists, 0);
  assert.equal(again.mergedPlaylists, 0);
  assert.equal(again.addedSongs, 0);
  assert.deepEqual(again.playlists, merged.playlists);

  // 排序辅助
  assert.deepEqual(moveListItem(['a', 'b', 'c'], 0, 2), ['b', 'c', 'a']);
});

test('所有共用坏文件样例均原子拒绝且支持 UTF-8 BOM', () => {
  const invalid = JSON.parse(readFixture('invalid-cases.json')) as {
    cases: Array<{ name: string; raw: string }>;
  };
  for (const item of invalid.cases) {
    assert.throws(() => decodePlaylistExchange(item.raw), `应拒绝坏样例: ${item.name}`);
  }
  const deepNested = '['.repeat(70) + ']'.repeat(70);
  assert.throws(() => decodePlaylistExchange(deepNested), '超过嵌套深度上限必须拒绝');

  const withBom = '\uFEFF' + readFixture('v1-single-mixed.json');
  assert.equal(decodePlaylistExchange(withBom).length, 1);
});
