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

  // 16 MiB 体积上限保护
  const oversized = '{"schema":"coda-omni.playlist-exchange","schemaVersion":1,"kind":"playlists","exportedAt":1,"playlists":[]}' + ' '.repeat(16 * 1024 * 1024);
  assert.throws(() => decodePlaylistExchange(oversized), '超过 16 MiB 文件必须拒绝');
});

test('大整数 ID 无损保留、cloud/song 同 ID 并存及 URL userinfo/敏感查询/递归路径签名彻底清洗', () => {
  const cloudBigint = decodePlaylistExchange(readFixture('v1-cloud-bigint-edge.json'));
  assert.equal(cloudBigint.length, 1);
  assert.deepEqual(
    cloudBigint[0]!.songs.map((s) => `${s.kind}:${s.sourceId}:${s.id}:${getSongKey(s)}`),
    [
      'song:source-alpha:9007199254740993:source-alpha:9007199254740993',
      'cloud:source-alpha:9007199254740993:source-alpha:cloud:9007199254740993',
      'song:source-beta:18446744073709551615:source-beta:18446744073709551615',
    ]
  );
  const reEncodedCloud = encodeSinglePlaylistExchange(cloudBigint[0]!, 1735345000000);
  const reDecodedCloud = decodePlaylistExchange(reEncodedCloud);
  assert.equal(reDecodedCloud[0]!.songs.length, 3);
  assert.equal(reDecodedCloud[0]!.songs[1]!.kind, 'cloud');
  assert.equal(reDecodedCloud[0]!.songs[0]!.id, '9007199254740993');
  assert.equal(reDecodedCloud[0]!.songs[2]!.id, '18446744073709551615');

  const leaked = decodePlaylistExchange(readFixture('legacy-bigint-and-leaks.json'));
  assert.equal(leaked.length, 1);
  assert.equal(leaked[0]!.coverUrl, undefined);
  assert.equal(leaked[0]!.songs[0]!.id, '9007199254740993');
  assert.equal(leaked[0]!.songs[1]!.id, '18446744073709551615');
  assert.equal(leaked[0]!.songs[0]!.coverUrl, undefined);
  assert.equal(leaked[0]!.songs[1]!.coverUrl, 'https://example.invalid/covers/clean.jpg?param=300y300');

  const exportedClean = encodeAllPlaylistsExchange(leaked, 1735345000000);
  for (const forbidden of [
    'user:pass@', 'hunter2', 'X-Amz-Signature', 'secretvkey', 'deadbeef99',
    'alice', 'private.flac', 'private.mp3', 'abcdef123456', 'signaturePayloadXYZ',
    '/api/proxy/', 'D:\\Secret', 'leak999', '/storage/emulated', '/tmp/hidden.flac',
    'ak-secret', 'emptyAfterStrip',
  ]) {
    assert.ok(!exportedClean.includes(forbidden), `不应残留泄漏内容: ${forbidden}`);
  }
  assert.equal(leaked[0]!.songs[0]!.data?.safeTag, 'keep-me');
  assert.equal((leaked[0]!.songs[0]!.data?.nested as Record<string, unknown>)?.keepNested, 'ok-nested');
  assert.deepEqual(leaked[0]!.songs[0]!.data?.items, ['safe-item']);
});

test('自选封面 coverImage 随歌单迁移往返、兼容旧文件、限制单图与 4 MiB 总量且绝不静默丢图', () => {
  const custom = decodePlaylistExchange(readFixture('v1-custom-cover.json'));
  assert.equal(custom.length, 1);
  assert.ok(custom[0]!.coverImage, '应保留有效 coverImage');
  assert.equal(custom[0]!.coverImage!.mimeType, 'image/png');
  assert.equal(custom[0]!.coverImage!.width, 64);
  assert.equal(custom[0]!.coverImage!.height, 64);

  const reEncoded = encodeSinglePlaylistExchange(custom[0]!, 1735349600000);
  const reDecoded = decodePlaylistExchange(reEncoded);
  assert.deepEqual(reDecoded[0]!.coverImage, custom[0]!.coverImage);

  // 冲突合并：已有封面不被覆盖，无封面歌单可采纳导入封面
  const noCover = { ...custom[0]!, coverImage: undefined };
  const adopted = mergeLocalPlaylists([noCover], custom, 1735349700000);
  assert.deepEqual(adopted.playlists[0]!.coverImage, custom[0]!.coverImage);
  assert.equal(adopted.mergedPlaylists, 1);

  // 超出单文件 4 MiB 总封面预算必须拒绝（绝不静默丢图）
  const validPng1x1 =
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
  const rawPng = Buffer.from(validPng1x1, 'base64');
  // 构造约 110 KiB 的合法 PNG（在 IEND 后或用合法大 IDAT 前构造合法尺寸 1x1 填充，保证每张 <= 128 KiB，40 张 > 4 MiB）
  const padBytes = Buffer.concat([rawPng, Buffer.alloc(110 * 1024)]);
  const bigCover = {
    mimeType: 'image/png' as const,
    width: 1,
    height: 1,
    dataBase64: padBytes.toString('base64'),
  };
  const many = Array.from({ length: 40 }, (_, i) => ({
    id: `pl-cov-${i}`,
    title: `封面预算-${i}`,
    coverImage: bigCover,
    createdAt: 1,
    updatedAt: 1,
    songs: [],
  }));
  assert.throws(() => encodeAllPlaylistsExchange(many, 1), /总大小超出限制/);
  const overBudgetJson = JSON.stringify({
    schema: PLAYLIST_EXCHANGE_SCHEMA,
    schemaVersion: PLAYLIST_EXCHANGE_VERSION,
    kind: 'playlists',
    exportedAt: 1,
    playlists: many,
  });
  assert.throws(() => decodePlaylistExchange(overBudgetJson), /总大小超出限制/);
});
