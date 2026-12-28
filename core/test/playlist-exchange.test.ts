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
  validatePlaylistCoverImage,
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

  // 超出单文件 4 MiB 总封面预算必须拒绝（绝不静默丢图）— 使用真实可完整解码的 ~110 KiB 合法 PNG
  const w = 192;
  const h = 192;
  const rawScanlines = Buffer.alloc((w * 3 + 1) * h);
  let seed = 0x12345678;
  for (let y = 0; y < h; y += 1) {
    const rowOff = y * (w * 3 + 1);
    rawScanlines[rowOff] = 0;
    for (let x = 0; x < w * 3; x += 1) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      rawScanlines[rowOff + 1 + x] = (seed >>> 24) & 0xff;
    }
  }
  const crc32Buf = (buf: Buffer): number => {
    let c = 0xffffffff;
    for (let i = 0; i < buf.length; i += 1) {
      c ^= buf[i]!;
      for (let k = 0; k < 8; k += 1) c = (c & 1) !== 0 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
    }
    return (~c) >>> 0;
  };
  const makeChunk = (type: string, data: Buffer): Buffer => {
    const head = Buffer.alloc(8);
    head.writeUInt32BE(data.length, 0);
    head.write(type, 4, 4, 'ascii');
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32Buf(Buffer.concat([head.subarray(4), data])), 0);
    return Buffer.concat([head, data, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  // 无压缩 zlib 存储块确保体积 ~110 KiB 且完全合法可解码
  const zlibParts: Buffer[] = [Buffer.from([0x78, 0x01])];
  let off = 0;
  while (off < rawScanlines.length) {
    const take = Math.min(65535, rawScanlines.length - off);
    const blkHead = Buffer.alloc(5);
    blkHead[0] = off + take === rawScanlines.length ? 1 : 0;
    blkHead.writeUInt16LE(take, 1);
    blkHead.writeUInt16LE((~take) & 0xffff, 3);
    zlibParts.push(blkHead, rawScanlines.subarray(off, off + take));
    off += take;
  }
  let a = 1;
  let b = 0;
  for (let i = 0; i < rawScanlines.length; i += 1) {
    a = (a + rawScanlines[i]!) % 65521;
    b = (b + a) % 65521;
  }
  const adler = Buffer.alloc(4);
  adler.writeUInt32BE(((b << 16) | a) >>> 0, 0);
  zlibParts.push(adler);
  const validBigPng = Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    makeChunk('IHDR', ihdr),
    makeChunk('IDAT', Buffer.concat(zlibParts)),
    makeChunk('IEND', Buffer.alloc(0)),
  ]);
  const bigCover = {
    mimeType: 'image/png' as const,
    width: w,
    height: h,
    dataBase64: validBigPng.toString('base64'),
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

test('纯 Core 缺少完整像素解码器时对基线 JPEG 同样 fail-closed 拒绝，且解码器返回 null/异常/尺寸不符均拒绝', () => {
  const validBaselineJpeg = {
    mimeType: 'image/jpeg' as const,
    width: 16,
    height: 16,
    dataBase64:
      '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAUDBAQEAwUEBAQFBQUGBwwIBwcHBw8LCwkMEQ8SEhEPERETFhwXExQaFRERGCEYGh0dHx8fExciJCIeJBweHx7/2wBDAQUFBQcGBw4ICA4eFBEUHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh7/wAARCAAQABADASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwCxRRRX6KfGn//Z',
  };
  const jpegPlaylistJson = JSON.stringify({
    schema: PLAYLIST_EXCHANGE_SCHEMA,
    schemaVersion: PLAYLIST_EXCHANGE_VERSION,
    kind: 'playlist',
    exportedAt: 1,
    playlists: [
      {
        id: 'pl-jpg-1',
        title: '基线JPEG封面',
        coverImage: validBaselineJpeg,
        createdAt: 1,
        updatedAt: 1,
        songs: [],
      },
    ],
  });

  // 1. 缺完整像素解码器时即使结构与熵流均合法，也必须 fail-closed 拒绝
  assert.throws(() => validatePlaylistCoverImage(validBaselineJpeg), /缺少 JPEG 完整像素解码器/);
  assert.throws(() => decodePlaylistExchange(jpegPlaylistJson), /缺少 JPEG 完整像素解码器/);

  // 2. 解码器返回 null / 抛错 / 尺寸不符一律拒绝
  assert.throws(() => validatePlaylistCoverImage(validBaselineJpeg, { pixelDecoder: () => null }), /返回空结果/);
  assert.throws(
    () =>
      validatePlaylistCoverImage(validBaselineJpeg, {
        pixelDecoder: () => {
          throw new Error('corrupt pixels');
        },
      }),
    /完整像素解码失败/
  );
  assert.throws(
    () => validatePlaylistCoverImage(validBaselineJpeg, { pixelDecoder: () => ({ width: 8, height: 8 }) }),
    /与声明/
  );

  // 3. 完整像素解码器核验通过时才接受
  const ok = decodePlaylistExchange(jpegPlaylistJson, 1, {
    coverPixelDecoder: () => ({ width: 16, height: 16 }),
  });
  assert.equal(ok.length, 1);
  assert.equal(ok[0]!.coverImage?.mimeType, 'image/jpeg');
});
