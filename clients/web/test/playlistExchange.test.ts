// Web 端歌单 JSON 导出文件名清洗、严格 UTF-8 解码与跨端统一协议集成单测。

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  PLAYLIST_EXCHANGE_MAX_BYTES,
  decodePlaylistExchange,
  encodeAllPlaylistsExchange,
  encodeSinglePlaylistExchange,
  getSongKey,
  mergeLocalPlaylists,
} from '@coda-omni/core';
import { buildPlaylistJsonFilename } from '../src/services/playlistFile.js';
import { verifyImportedCoversInBrowser } from '../src/services/playlistCover.js';
import {
  commitLocalPlaylistsPersistence,
  formatPlatformSyncNotice,
  syncPlatformPlaylistsAtomic,
} from '../src/services/playlistStorage.js';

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

test('Web 端严格 UTF-8 解码拒绝非法字节序列', () => {
  const decoder = new TextDecoder('utf-8', { fatal: true });
  assert.throws(() => decoder.decode(new Uint8Array([0xff, 0xfe, 0x7b, 0x7d])));
});

test('Web 端可无损读写统一 v1 单/全量歌单、cloud+大整数与重命名删歌删单', () => {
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

  // 重命名、移除曲目、删除歌单回归
  const renamed = {
    ...merged.playlists[0]!,
    title: '夜航重命名',
    songs: merged.playlists[0]!.songs.filter((s) => getSongKey(s) !== 'source-beta:1001'),
  };
  const singleJson = encodeSinglePlaylistExchange(renamed, 1735349000000);
  assert.equal(JSON.parse(singleJson).kind, 'playlist');
  const decodedRenamed = decodePlaylistExchange(singleJson);
  assert.equal(decodedRenamed[0]!.title, '夜航重命名');
  assert.equal(decodedRenamed[0]!.songs.length, 3);

  const emptyAllJson = encodeAllPlaylistsExchange([], 1735349000000);
  assert.deepEqual(decodePlaylistExchange(emptyAllJson), []);

  // cloud + 大整数 ID 同源共存
  const cloudRaw = fs.readFileSync(path.join(FIXTURES_DIR, 'v1-cloud-bigint-edge.json'), 'utf-8');
  const cloudLists = decodePlaylistExchange(cloudRaw);
  assert.equal(cloudLists[0]!.songs.length, 3);
  assert.equal(cloudLists[0]!.songs[1]!.kind, 'cloud');
  assert.equal(cloudLists[0]!.songs[2]!.id, '18446744073709551615');

  // 16 MiB 边界校验
  const prefix =
    '{"schema":"coda-omni.playlist-exchange","schemaVersion":1,"kind":"playlist","exportedAt":1,"playlists":[{"id":"p","title":"big","description":"';
  const suffix = '","songs":[]}]}';
  const exactPad = PLAYLIST_EXCHANGE_MAX_BYTES - Buffer.byteLength(prefix) - Buffer.byteLength(suffix);
  assert.equal(decodePlaylistExchange(prefix + 'a'.repeat(exactPad) + suffix).length, 1);
  assert.throws(() => decodePlaylistExchange(prefix + 'a'.repeat(exactPad + 1) + suffix));

  // 自选封面迁移往返与默认不随同步快照上传
  const customCoverRaw = fs.readFileSync(path.join(FIXTURES_DIR, 'v1-custom-cover.json'), 'utf-8');
  const customLists = decodePlaylistExchange(customCoverRaw);
  assert.equal(customLists.length, 1);
  assert.equal(customLists[0]!.coverImage?.width, 64);
  const customExport = encodeSinglePlaylistExchange(customLists[0]!, 1735349600000);
  assert.deepEqual(decodePlaylistExchange(customExport)[0]!.coverImage, customLists[0]!.coverImage);
  // 模拟 Bridge /api/sync 快照构建剥离 coverImage
  const syncPlaylists = customLists.map(({ coverImage: _offline, ...rest }) => rest);
  assert.equal('coverImage' in syncPlaylists[0]!, false);
});

test('Web 端本地持久化配额超限或写失败时完整回滚内存并保留原存储数据', () => {
  const store = new Map<string, string>();
  const prev = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-single-mixed.json'), 'utf-8'));
  const incoming = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-custom-cover.json'), 'utf-8'));
  store.set('coda-omni:playlists:v1', JSON.stringify(prev));

  const quotaStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: () => {
      const err = new Error('Quota exceeded');
      err.name = 'QuotaExceededError';
      throw err;
    },
  };
  const failed = commitLocalPlaylistsPersistence(quotaStorage, 'coda-omni:playlists:v1', prev, [...prev, ...incoming]);
  assert.equal(failed.ok, false);
  assert.deepEqual(failed.playlists, prev);
  assert.ok(failed.error && failed.error.includes('存储空间已满'));
  assert.equal(store.get('coda-omni:playlists:v1'), JSON.stringify(prev));

  const okStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => {
      store.set(k, v);
    },
  };
  const succeeded = commitLocalPlaylistsPersistence(okStorage, 'coda-omni:playlists:v1', prev, [...prev, ...incoming]);
  assert.equal(succeeded.ok, true);
  assert.equal(succeeded.playlists.length, 2);
  assert.equal(JSON.parse(store.get('coda-omni:playlists:v1')!).length, 2);
});

test('Web 端导入封面校验在缺少图像解码器或解码失败时严格 fail-closed 拒绝', async () => {
  const customLists = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-custom-cover.json'), 'utf-8'));
  const origCreate = (globalThis as Record<string, unknown>).createImageBitmap;
  const origImage = (globalThis as Record<string, unknown>).Image;
  try {
    // 1. 无 createImageBitmap 且无 Image 时必须 fail-closed 拒绝
    delete (globalThis as Record<string, unknown>).createImageBitmap;
    delete (globalThis as Record<string, unknown>).Image;
    await assert.rejects(() => verifyImportedCoversInBrowser(customLists), /缺少图像像素解码器/);

    // 2. 无封面歌单不需要图像解码器，正常放行
    const noCoverLists = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-single-mixed.json'), 'utf-8'));
    await verifyImportedCoversInBrowser(noCoverLists);

    // 3. createImageBitmap 解码失败时整批拒绝
    (globalThis as Record<string, unknown>).createImageBitmap = async () => {
      throw new Error('decode failed');
    };
    await assert.rejects(() => verifyImportedCoversInBrowser(customLists), /解码失败/);

    // 4. createImageBitmap 解码尺寸匹配时放行
    let closed = false;
    (globalThis as Record<string, unknown>).createImageBitmap = async () => ({
      width: 64,
      height: 64,
      close: () => {
        closed = true;
      },
    });
    await verifyImportedCoversInBrowser(customLists);
    assert.equal(closed, true);
  } finally {
    if (origCreate === undefined) delete (globalThis as Record<string, unknown>).createImageBitmap;
    else (globalThis as Record<string, unknown>).createImageBitmap = origCreate;
    if (origImage === undefined) delete (globalThis as Record<string, unknown>).Image;
    else (globalThis as Record<string, unknown>).Image = origImage;
  }
});

test('Web 端按歌单原子提交（新建含首曲与批量同步）在写失败时不残留空歌单且准确统计部分失败', () => {
  const prev = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-single-mixed.json'), 'utf-8'));
  const firstSong = prev[0]!.songs[0]!;
  const backing = new Map<string, string>([['coda-omni:playlists:v1', JSON.stringify(prev)]]);
  let remainingWrites = 1;
  const flakyStorage = {
    getItem: (k: string) => backing.get(k) ?? null,
    setItem: (k: string, v: string) => {
      if (remainingWrites <= 0) {
        const err = new Error('Quota exceeded');
        err.name = 'QuotaExceededError';
        throw err;
      }
      remainingWrites -= 1;
      backing.set(k, v);
    },
  };

  // 第 1 次新建含首曲原子落库成功
  const created1 = {
    id: 'pl-atomic-1',
    title: '原子歌单1',
    createdAt: 10,
    updatedAt: 10,
    songs: [firstSong],
  };
  const r1 = commitLocalPlaylistsPersistence(flakyStorage, 'coda-omni:playlists:v1', prev, [created1, ...prev]);
  assert.equal(r1.ok, true);
  assert.equal(r1.playlists.length, 2);
  assert.equal(r1.playlists[0]!.songs.length, 1);

  // 第 2 次新建含曲目因配额失败整笔回滚，既不残留空歌单也不丢失第 1 个已成功歌单
  const created2 = {
    id: 'pl-atomic-2',
    title: '原子歌单2',
    createdAt: 11,
    updatedAt: 11,
    songs: [firstSong],
  };
  const r2 = commitLocalPlaylistsPersistence(flakyStorage, 'coda-omni:playlists:v1', r1.playlists, [created2, ...r1.playlists]);
  assert.equal(r2.ok, false);
  assert.deepEqual(r2.playlists, r1.playlists);
  const persisted = JSON.parse(backing.get('coda-omni:playlists:v1')!);
  assert.equal(persisted.length, 2);
  assert.equal(persisted[0].id, 'pl-atomic-1');
});

test('Web 端平台歌单同步：详情失败跳过创建、正常空列表允许创建、写失败中止并区分已保存/失败/未尝试', async () => {
  const prev = decodePlaylistExchange(fs.readFileSync(path.join(FIXTURES_DIR, 'v1-single-mixed.json'), 'utf-8'));
  const sampleSong = prev[0]!.songs[0]!;
  const remotePlaylists = [
    { id: 'r1', title: '详情抛错歌单' },
    { id: 'r2', title: '正常空歌单' },
    { id: 'r3', title: '含曲目成功歌单' },
    { id: 'r4', title: '触发写失败歌单' },
    { id: 'r5', title: '未尝试歌单A' },
    { id: 'r6', title: '未尝试歌单B' },
  ];

  const createdTitles: string[] = [];
  const fetchedIds: string[] = [];
  const summary = await syncPlatformPlaylistsAtomic(
    remotePlaylists,
    { id: 'source-alpha', name: '测试平台', shortName: '测试' },
    async (pl) => {
      fetchedIds.push(pl.id);
      if (pl.id === 'r1') throw new Error('network error');
      if (pl.id === 'r2') return { songs: [] };
      return { songs: [sampleSong] };
    },
    (title, description, tracks) => {
      if (title.startsWith('触发写失败歌单')) return null;
      createdTitles.push(title);
      return {
        id: `local-${createdTitles.length}`,
        title,
        description,
        createdAt: 1,
        updatedAt: 1,
        songs: tracks,
      };
    }
  );

  assert.deepEqual(summary, { saved: 2, detailFailed: 1, writeFailed: 1, untried: 2 });
  assert.equal(summary.saved + summary.detailFailed + summary.writeFailed + summary.untried, remotePlaylists.length);
  // r1 详情失败不创建；r2 正常返回空列表允许创建；r3 成功；r4 写失败中止后 r5/r6 不再拉取或尝试
  assert.deepEqual(createdTitles, ['正常空歌单 · 测试', '含曲目成功歌单 · 测试']);
  assert.deepEqual(fetchedIds, ['r1', 'r2', 'r3', 'r4']);

  const notice = formatPlatformSyncNotice('测试平台', 3, summary);
  assert.ok(notice.includes('已保存歌单 2 个'));
  assert.ok(notice.includes('1 个歌单详情拉取失败已跳过'));
  assert.ok(notice.includes('1 个歌单写入本地存储失败'));
  assert.ok(notice.includes('2 个歌单未尝试'));
});
