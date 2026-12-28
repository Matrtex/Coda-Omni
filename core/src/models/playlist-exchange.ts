// 全端统一版本化歌单 JSON 编解码、旧格式兼容、混合来源去重合并与坏文件保护。

import { formatAlbumName, formatArtists, getSongKey } from './music.js';
import type { AlbumRef, ArtistCredit, JSONValue, LocalPlaylist, PlaylistCoverImage, Song } from './music.js';
import {
  PLAYLIST_COVER_MAX_BYTES,
  PLAYLIST_COVER_MAX_DIMENSION,
  PLAYLIST_COVER_TOTAL_MAX_BYTES,
  playlistCoverImageToDataUri,
  probeImageDimensions,
  validatePlaylistCoverImage,
  type PlaylistCoverPixelDecoder,
  type PlaylistCoverValidateOptions,
} from './playlist-cover.js';
import {
  PLAYLIST_EXCHANGE_MAX_BYTES,
  PLAYLIST_EXCHANGE_MAX_DEPTH,
  assertStrictIntegerJsonFields,
  checkPlaylistRawLimits,
  cleanText,
  hasControlChars,
  quoteLargeIntegerIdFields,
  sanitizePortableCoverUrl,
  sanitizePortableData,
} from './playlist-sanitize.js';

export {
  PLAYLIST_COVER_MAX_BYTES,
  PLAYLIST_COVER_MAX_DIMENSION,
  PLAYLIST_COVER_TOTAL_MAX_BYTES,
  PLAYLIST_EXCHANGE_MAX_BYTES,
  PLAYLIST_EXCHANGE_MAX_DEPTH,
  playlistCoverImageToDataUri,
  probeImageDimensions,
  sanitizePortableCoverUrl,
  sanitizePortableData,
  validatePlaylistCoverImage,
  type PlaylistCoverPixelDecoder,
  type PlaylistCoverValidateOptions,
};

export const PLAYLIST_EXCHANGE_SCHEMA = 'coda-omni.playlist-exchange' as const;
export const PLAYLIST_EXCHANGE_VERSION = 1 as const;

export type PlaylistExchangeKind = 'playlist' | 'playlists';

export interface PortableSongRef {
  id: string;
  sourceId: string;
  title: string;
  artists?: ArtistCredit[];
  artistText?: string;
  album?: AlbumRef;
  albumName?: string;
  durationMs?: number;
  coverUrl?: string;
  kind?: 'song' | 'cloud' | 'local';
  data?: Record<string, JSONValue>;
}

export interface PortablePlaylistEntry {
  id: string;
  title: string;
  description?: string;
  coverUrl?: string;
  coverImage?: PlaylistCoverImage;
  createdAt: number;
  updatedAt: number;
  songs: PortableSongRef[];
}

export interface PlaylistExchangeEnvelopeV1 {
  schema: typeof PLAYLIST_EXCHANGE_SCHEMA;
  schemaVersion: typeof PLAYLIST_EXCHANGE_VERSION;
  kind: PlaylistExchangeKind;
  exportedAt: number;
  playlists: PortablePlaylistEntry[];
}

export interface PlaylistMergeResult {
  playlists: LocalPlaylist[];
  addedPlaylists: number;
  mergedPlaylists: number;
  addedSongs: number;
}

function normalizeObjectKeys(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(obj)) {
    if (!k) continue;
    const camel = k.charAt(0).toLowerCase() + k.slice(1);
    if (!(camel in out)) out[camel] = v;
  }
  return out;
}

function readIdentity(obj: Record<string, unknown>, key: string, maxLen: number): string {
  const value = obj[key];
  let text = '';
  if (typeof value === 'string') {
    text = value.trim();
  } else if (typeof value === 'number' && Number.isInteger(value)) {
    text = String(value);
  } else {
    throw new Error(`缺少有效标识字段: ${key}`);
  }
  if (!text || text.toLowerCase() === 'null' || text.length > maxLen || hasControlChars(text)) {
    throw new Error(`非法标识字段: ${key}`);
  }
  return text;
}

function normalizePlaylistTitle(raw: unknown): string {
  if (typeof raw !== 'string') throw new Error('歌单标题必须为字符串');
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 100 || hasControlChars(trimmed)) {
    throw new Error('歌单标题为空或包含非法字符');
  }
  return trimmed;
}

function parseArtists(obj: Record<string, unknown>): { artists: ArtistCredit[]; artistText: string } {
  const rawArtists = obj.artists;
  const list: ArtistCredit[] = [];
  if (Array.isArray(rawArtists)) {
    for (const item of rawArtists) {
      if (typeof item === 'string') {
        const name = cleanText(item, 256);
        if (name) list.push({ name });
      } else if (item && typeof item === 'object' && !Array.isArray(item)) {
        const rec = normalizeObjectKeys(item as Record<string, unknown>);
        const name = cleanText(rec.name, 256);
        if (name) {
          const id = cleanText(rec.id, 256);
          list.push(id ? { id, name } : { name });
        }
      }
    }
  } else if (typeof rawArtists === 'string') {
    const name = cleanText(rawArtists, 256);
    if (name) list.push({ name });
  }
  const artistTextRaw = cleanText(obj.artistText ?? obj.artist, 512);
  if (list.length === 0 && artistTextRaw) {
    const artistId = cleanText(obj.artistId, 256);
    const parts = artistTextRaw
      .split(/\s*\/\s*/)
      .map((p) => p.trim())
      .filter(Boolean);
    if (parts.length === 1 && artistId) {
      list.push({ id: artistId, name: parts[0]! });
    } else {
      for (const name of parts) list.push({ name });
    }
  }
  const artistText = artistTextRaw || (list.length > 0 ? formatArtists(list) : '');
  return { artists: list, artistText };
}

function parseAlbum(obj: Record<string, unknown>): { album?: AlbumRef; albumName?: string } {
  let id = cleanText(obj.albumId, 256);
  let name = cleanText(obj.albumName, 512);
  const rawAlbum = obj.album;
  if (typeof rawAlbum === 'string') {
    if (!name) name = cleanText(rawAlbum, 512);
  } else if (rawAlbum && typeof rawAlbum === 'object' && !Array.isArray(rawAlbum)) {
    const rec = normalizeObjectKeys(rawAlbum as Record<string, unknown>);
    if (!name) name = cleanText(rec.name ?? rec.title, 512);
    if (!id) id = cleanText(rec.id, 256);
  }
  if (!name) return {};
  return { album: id ? { id, name } : { name }, albumName: name };
}

function dedupeSongs(songs: Song[]): Song[] {
  const seen = new Set<string>();
  const out: Song[] = [];
  for (const song of songs) {
    const key = getSongKey(song);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(song);
  }
  return out;
}

function songToPortable(song: Song): PortableSongRef {
  const id = cleanText(song.id, 512);
  const sourceId = cleanText(song.sourceId, 128) || 'local';
  const title = cleanText(song.title, 512);
  if (!id || !title) throw new Error('导出曲目缺少 id 或 title');
  const artistsArr: ArtistCredit[] = Array.isArray(song.artists)
    ? song.artists
        .map((a) => {
          if (typeof a === 'string') {
            const name = cleanText(a, 256);
            return name ? { name } : null;
          }
          const name = cleanText(a?.name, 256);
          if (!name) return null;
          const aid = cleanText(a?.id, 256);
          return aid ? { id: aid, name } : { name };
        })
        .filter((a): a is ArtistCredit => a !== null)
    : typeof song.artists === 'string' && cleanText(song.artists, 256)
      ? [{ name: cleanText(song.artists, 256) }]
      : [];
  const artistText = formatArtists(artistsArr.length > 0 ? artistsArr : song.artists);
  const albumName = cleanText(formatAlbumName(song.album), 512);
  const albumId = song.album && typeof song.album === 'object' ? cleanText(song.album.id, 256) : '';
  const durationMs =
    typeof song.durationMs === 'number' && Number.isFinite(song.durationMs) && song.durationMs > 0
      ? Math.round(song.durationMs)
      : undefined;
  const coverUrl = sanitizePortableCoverUrl(song.coverUrl);
  const kind =
    song.kind === 'cloud' || song.kind === 'local' || song.kind === 'song'
      ? song.kind
      : sourceId.toLowerCase() === 'local'
        ? 'local'
        : 'song';
  const data = sanitizePortableData(song.data);

  const ref: PortableSongRef = { id, sourceId, title };
  if (artistsArr.length > 0) ref.artists = artistsArr;
  if (artistText && artistText !== '未知歌手') ref.artistText = artistText;
  if (albumName) {
    ref.album = albumId ? { id: albumId, name: albumName } : { name: albumName };
    ref.albumName = albumName;
  }
  if (durationMs !== undefined) ref.durationMs = durationMs;
  if (coverUrl) ref.coverUrl = coverUrl;
  ref.kind = kind;
  if (data) ref.data = data;
  return ref;
}

export interface PlaylistExchangeCodecOptions {
  deferPlatformCoverDecode?: boolean;
  coverPixelDecoder?: PlaylistCoverPixelDecoder;
}

function playlistToPortable(
  playlist: LocalPlaylist,
  fallbackNow: number,
  coverBudget: { totalBytes: number },
  coverOpts?: PlaylistCoverValidateOptions
): PortablePlaylistEntry {
  const title = normalizePlaylistTitle(playlist.title);
  const id = cleanText(playlist.id, 256) || `pl-${fallbackNow}`;
  const createdAt =
    typeof playlist.createdAt === 'number' && Number.isFinite(playlist.createdAt) && playlist.createdAt >= 0
      ? Math.round(playlist.createdAt)
      : fallbackNow;
  const updatedAt =
    typeof playlist.updatedAt === 'number' && Number.isFinite(playlist.updatedAt) && playlist.updatedAt >= 0
      ? Math.round(playlist.updatedAt)
      : createdAt;
  const entry: PortablePlaylistEntry = {
    id,
    title,
    createdAt,
    updatedAt,
    songs: dedupeSongs(playlist.songs).map(songToPortable),
  };
  const description = cleanText(playlist.description, 2000);
  if (description) entry.description = description;
  const coverUrl = sanitizePortableCoverUrl(playlist.coverUrl);
  if (coverUrl) entry.coverUrl = coverUrl;
  if (playlist.coverImage !== undefined && playlist.coverImage !== null) {
    const validated = validatePlaylistCoverImage(playlist.coverImage, coverOpts);
    coverBudget.totalBytes += validated.byteLength;
    if (coverBudget.totalBytes > PLAYLIST_COVER_TOTAL_MAX_BYTES) {
      throw new Error(`歌单内嵌封面总大小超出限制（最大 ${PLAYLIST_COVER_TOTAL_MAX_BYTES / (1024 * 1024)} MiB）`);
    }
    entry.coverImage = validated.cover;
  }
  return entry;
}

/** 导出单个本地歌单为全端统一 v1 JSON。 */
export function encodeSinglePlaylistExchange(
  playlist: LocalPlaylist,
  now = Date.now(),
  options?: PlaylistExchangeCodecOptions
): string {
  const budget = { totalBytes: 0 };
  const coverOpts: PlaylistCoverValidateOptions = {
    deferPlatformDecode: options?.deferPlatformCoverDecode === true,
    pixelDecoder: options?.coverPixelDecoder,
  };
  const payload: PlaylistExchangeEnvelopeV1 = {
    schema: PLAYLIST_EXCHANGE_SCHEMA,
    schemaVersion: PLAYLIST_EXCHANGE_VERSION,
    kind: 'playlist',
    exportedAt: Math.round(now),
    playlists: [playlistToPortable(playlist, Math.round(now), budget, coverOpts)],
  };
  return JSON.stringify(payload, null, 2);
}

/** 导出全部本地歌单为全端统一 v1 JSON。 */
export function encodeAllPlaylistsExchange(
  playlists: LocalPlaylist[],
  now = Date.now(),
  options?: PlaylistExchangeCodecOptions
): string {
  const ts = Math.round(now);
  const budget = { totalBytes: 0 };
  const coverOpts: PlaylistCoverValidateOptions = {
    deferPlatformDecode: options?.deferPlatformCoverDecode === true,
    pixelDecoder: options?.coverPixelDecoder,
  };
  const payload: PlaylistExchangeEnvelopeV1 = {
    schema: PLAYLIST_EXCHANGE_SCHEMA,
    schemaVersion: PLAYLIST_EXCHANGE_VERSION,
    kind: 'playlists',
    exportedAt: ts,
    playlists: playlists.map((pl) => playlistToPortable(pl, ts, budget, coverOpts)),
  };
  return JSON.stringify(payload, null, 2);
}

function parseSongObject(raw: unknown): Song {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) throw new Error('曲目条目必须为对象');
  const obj = normalizeObjectKeys(raw as Record<string, unknown>);
  const sourceId = readIdentity(obj, 'sourceId', 128);
  const id = readIdentity(obj, 'id', 512);
  if (typeof obj.title !== 'string') throw new Error('曲目缺少标题');
  const title = cleanText(obj.title, 512);
  if (!title) throw new Error('曲目标题不能为空');
  const { artists, artistText } = parseArtists(obj);
  const { album } = parseAlbum(obj);
  const durationRaw = obj.durationMs;
  const durationMs =
    typeof durationRaw === 'number' && Number.isFinite(durationRaw) && durationRaw > 0
      ? Math.round(durationRaw)
      : undefined;
  const coverUrl = sanitizePortableCoverUrl(obj.coverUrl);
  let kind: Song['kind'];
  if ('kind' in obj && obj.kind !== undefined && obj.kind !== null) {
    if (typeof obj.kind !== 'string') throw new Error('曲目 kind 必须为字符串');
    const rawKind = obj.kind.trim().toLowerCase();
    if (rawKind !== 'cloud' && rawKind !== 'local' && rawKind !== 'song') {
      throw new Error(`不支持的曲目类型 kind: ${obj.kind}`);
    }
    kind = rawKind;
  } else {
    kind = sourceId.toLowerCase() === 'local' ? 'local' : 'song';
  }
  const data = sanitizePortableData(obj.data);
  const song: Song = {
    id,
    sourceId,
    title,
    artists: artists.length > 0 ? artists : artistText,
    kind,
  };
  if (album) song.album = album;
  if (durationMs !== undefined) song.durationMs = durationMs;
  if (coverUrl) song.coverUrl = coverUrl;
  if (data) song.data = data;
  return song;
}

function parsePlaylistArray(
  rows: unknown[],
  fallbackNow: number,
  coverOpts?: PlaylistCoverValidateOptions
): LocalPlaylist[] {
  if (rows.length === 0) return [];
  const first = rows[0];
  if (!first || typeof first !== 'object' || Array.isArray(first)) throw new Error('列表元素必须为对象');
  const firstNorm = normalizeObjectKeys(first as Record<string, unknown>);
  if (!('songs' in firstNorm) && !('tracks' in firstNorm)) {
    return [
      {
        id: `pl-import-${fallbackNow}`,
        title: '导入的歌曲',
        createdAt: fallbackNow,
        updatedAt: fallbackNow,
        songs: dedupeSongs(rows.map(parseSongObject)),
      },
    ];
  }
  const parsed: LocalPlaylist[] = [];
  let totalCoverBytes = 0;
  for (let i = 0; i < rows.length; i++) {
    const item = rows[i];
    if (!item || typeof item !== 'object' || Array.isArray(item)) throw new Error('歌单条目必须为对象');
    const obj = normalizeObjectKeys(item as Record<string, unknown>);
    if (obj.isCloud === true) continue;
    const title = normalizePlaylistTitle(obj.title ?? obj.name);
    const rawSongs = obj.songs ?? obj.tracks;
    if (!Array.isArray(rawSongs)) throw new Error(`歌单「${title}」缺少有效的 songs 数组`);
    const songs = dedupeSongs(rawSongs.map(parseSongObject));
    const id =
      'id' in obj && obj.id !== undefined && obj.id !== null
        ? readIdentity(obj, 'id', 256)
        : `pl-import-${fallbackNow}-${i}`;
    const createdAt =
      typeof obj.createdAt === 'number' && Number.isFinite(obj.createdAt) && obj.createdAt >= 0
        ? Math.round(obj.createdAt)
        : fallbackNow;
    const updatedAt =
      typeof obj.updatedAt === 'number' && Number.isFinite(obj.updatedAt) && obj.updatedAt >= 0
        ? Math.round(obj.updatedAt)
        : createdAt;
    const description = cleanText(obj.description, 2000);
    const coverUrl = sanitizePortableCoverUrl(obj.coverUrl);
    let coverImage: PlaylistCoverImage | undefined;
    if ('coverImage' in obj && obj.coverImage !== undefined && obj.coverImage !== null) {
      const validated = validatePlaylistCoverImage(obj.coverImage, coverOpts);
      totalCoverBytes += validated.byteLength;
      if (totalCoverBytes > PLAYLIST_COVER_TOTAL_MAX_BYTES) {
        throw new Error(`歌单内嵌封面总大小超出限制（最大 ${PLAYLIST_COVER_TOTAL_MAX_BYTES / (1024 * 1024)} MiB）`);
      }
      coverImage = validated.cover;
    }
    const playlist: LocalPlaylist = { id, title, createdAt, updatedAt, songs };
    if (description) playlist.description = description;
    if (coverUrl) playlist.coverUrl = coverUrl;
    if (coverImage) playlist.coverImage = coverImage;
    parsed.push(playlist);
  }
  return mergeLocalPlaylists([], parsed, fallbackNow).playlists;
}

/** 解码统一 v1 或旧版 WPF/Web/Android/单歌单/单曲 JSON；有任何版本标记时严格校验根 kind 与版本。 */
export function decodePlaylistExchange(
  raw: string,
  now = Date.now(),
  options?: PlaylistExchangeCodecOptions
): LocalPlaylist[] {
  const stripped = checkPlaylistRawLimits(raw);
  assertStrictIntegerJsonFields(stripped);
  const root: unknown = JSON.parse(quoteLargeIntegerIdFields(stripped));
  const fallbackNow = Math.round(now);
  const coverOpts: PlaylistCoverValidateOptions = {
    deferPlatformDecode: options?.deferPlatformCoverDecode === true,
    pixelDecoder: options?.coverPixelDecoder,
  };

  if (Array.isArray(root)) return parsePlaylistArray(root, fallbackNow, coverOpts);
  if (!root || typeof root !== 'object') throw new Error('需要歌单或歌曲 JSON 对象/数组');
  const obj = normalizeObjectKeys(root as Record<string, unknown>);

  const hasVersionedMarker =
    'schema' in obj || 'schemaVersion' in obj || 'formatVersion' in obj || 'protocolVersion' in obj;
  if (hasVersionedMarker) {
    if ('formatVersion' in obj || 'protocolVersion' in obj) {
      throw new Error('不支持的歌单协议版本标记');
    }
    if (obj.schema !== PLAYLIST_EXCHANGE_SCHEMA) {
      throw new Error(`不支持的歌单协议 schema: ${String(obj.schema)}`);
    }
    if (obj.schemaVersion !== PLAYLIST_EXCHANGE_VERSION) {
      throw new Error(`不支持的歌单协议版本: ${String(obj.schemaVersion)}`);
    }
    if (obj.kind !== 'playlist' && obj.kind !== 'playlists') {
      throw new Error(`统一歌单 JSON 缺少或包含非法根 kind: ${String(obj.kind)}`);
    }
    if (
      !('exportedAt' in obj) ||
      typeof obj.exportedAt !== 'number' ||
      !Number.isInteger(obj.exportedAt) ||
      obj.exportedAt < 0
    ) {
      throw new Error('统一歌单 JSON 缺少或包含非法 exportedAt');
    }
    if (!Array.isArray(obj.playlists)) {
      throw new Error('统一歌单 JSON 缺少有效的 playlists 数组');
    }
    if (obj.kind === 'playlist' && obj.playlists.length !== 1) {
      throw new Error('单歌单导出文件必须仅包含 1 个歌单');
    }
    return parsePlaylistArray(obj.playlists, fallbackNow, coverOpts);
  }

  if ('version' in obj) {
    if (obj.version !== 1 || !Array.isArray(obj.playlists)) {
      throw new Error(`不支持的快照版本: ${String(obj.version)}`);
    }
    return parsePlaylistArray(obj.playlists, fallbackNow, coverOpts);
  }

  if (Array.isArray(obj.localPlaylists)) return parsePlaylistArray(obj.localPlaylists, fallbackNow, coverOpts);
  if (Array.isArray(obj.playlists)) return parsePlaylistArray(obj.playlists, fallbackNow, coverOpts);
  if (Array.isArray(obj.songs) && !('title' in obj) && !('name' in obj)) {
    return parsePlaylistArray(obj.songs, fallbackNow, coverOpts);
  }
  return parsePlaylistArray([obj], fallbackNow, coverOpts);
}

/** 按 id 优先、忽略大小写标题兜底执行冲突合并，保留原序与原标题并按 songKey 去重。 */
export function mergeLocalPlaylists(
  existing: LocalPlaylist[],
  incoming: LocalPlaylist[],
  now = Date.now()
): PlaylistMergeResult {
  const ts = Math.round(now);
  const result: LocalPlaylist[] = existing.map((pl) => ({ ...pl, songs: [...pl.songs] }));
  let addedPlaylists = 0;
  let mergedPlaylists = 0;
  let addedSongs = 0;

  for (const item of incoming) {
    const cleanIncomingSongs = dedupeSongs(item.songs);
    let idx = result.findIndex((pl) => pl.id === item.id);
    if (idx < 0) {
      const targetTitle = item.title.trim().toLowerCase();
      idx = result.findIndex((pl) => pl.title.trim().toLowerCase() === targetTitle);
    }
    if (idx < 0) {
      result.push({ ...item, songs: cleanIncomingSongs });
      addedPlaylists += 1;
      addedSongs += cleanIncomingSongs.length;
      continue;
    }

    const prev = result[idx]!;
    const mergedSongs = dedupeSongs([...prev.songs, ...cleanIncomingSongs]);
    const songDelta = mergedSongs.length - prev.songs.length;
    const nextDescription = prev.description?.trim() ? prev.description : item.description;
    const nextCoverUrl = prev.coverUrl?.trim() ? prev.coverUrl : item.coverUrl;
    const nextCoverImage = prev.coverImage ?? item.coverImage;
    const metaChanged =
      nextDescription !== prev.description ||
      nextCoverUrl !== prev.coverUrl ||
      nextCoverImage !== prev.coverImage;

    if (songDelta > 0 || metaChanged) {
      result[idx] = {
        ...prev,
        description: nextDescription,
        coverUrl: nextCoverUrl,
        coverImage: nextCoverImage,
        updatedAt: Math.max(prev.updatedAt, ts),
        songs: mergedSongs,
      };
      mergedPlaylists += 1;
      addedSongs += songDelta;
    }
  }

  return { playlists: result, addedPlaylists, mergedPlaylists, addedSongs };
}

/** 将数组元素从 from 下标移动到 to 下标（越界或同位时返回原副本）。 */
export function moveListItem<T>(items: readonly T[], from: number, to: number): T[] {
  if (from < 0 || to < 0 || from >= items.length || to >= items.length || from === to) {
    return [...items];
  }
  const next = [...items];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved!);
  return next;
}
