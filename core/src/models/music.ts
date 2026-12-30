// 核心音乐领域模型与统一格式化工具（干净室独立实现）

export type JSONPrimitive = null | boolean | number | string;
export type JSONValue = JSONPrimitive | JSONValue[] | { [key: string]: JSONValue };

/** 统一音质档位标识（与 .codaplugin 协议兼容） */
export type Quality =
  | 'standard'
  | 'higher'
  | 'exhigh'
  | 'lossless'
  | 'hires'
  | 'jyeffect'
  | 'sky'
  | 'jymaster';

/** 音质档位顺序（从低到高） */
export const QUALITY_ORDER: readonly Quality[] = [
  'standard',
  'higher',
  'exhigh',
  'lossless',
  'hires',
  'jyeffect',
  'sky',
  'jymaster',
];

/** 统一音质中文展示名称 */
export const QUALITY_DISPLAY_NAME: Record<Quality, string> = {
  standard: '标准',
  higher: '较高',
  exhigh: '极高',
  lossless: '无损',
  hires: 'Hi-Res',
  jyeffect: '音效',
  sky: '全景声',
  jymaster: '母带',
};

/** 扩展音质键兜底展示名（与 Hub 统一为 无损 / 高质量 / 试听，不污染通用降级序列） */
export const EXTRA_QUALITY_DISPLAY_NAME: Record<string, string> = {
  'aac-256': '高质量',
  aac256: '高质量',
  aac_256: '高质量',
  alac: '无损',
  trial: '试听',
  preview: '试听',
  '128k': '标准',
  low: '标准',
  '192k': '较高',
  medium: '较高',
  high: '极高',
  '320k': '极高',
  hq: '极高',
  sq: '无损',
  flac: '无损',
  hr: 'Hi-Res',
  'hi-res': 'Hi-Res',
  hi_res: 'Hi-Res',
  flac24bit: 'Hi-Res',
  effect: '音效',
  surround: '音效',
  atmos: '全景声',
  dolby: '全景声',
  spatial: '全景声',
  immersive: '全景声',
  master: '母带',
};

/** 返回可识别标准或扩展音质键的规范中文名，未知键返回 null */
export function getKnownQualityDisplayName(quality?: string): string | null {
  const key = quality?.trim() ?? '';
  if (!key) return null;
  const lower = key.toLowerCase();
  if (Object.hasOwn(QUALITY_DISPLAY_NAME, lower)) return QUALITY_DISPLAY_NAME[lower as Quality];
  return Object.hasOwn(EXTRA_QUALITY_DISPLAY_NAME, lower) ? EXTRA_QUALITY_DISPLAY_NAME[lower]! : null;
}

/** 将标准或扩展音质键解析为用户可读展示名 */
export function getQualityDisplayName(quality: string): string {
  const key = quality.trim();
  if (!key) return quality;
  return getKnownQualityDisplayName(key) ?? key;
}

export interface ArtistCredit {
  id?: string;
  name: string;
  coverUrl?: string;
}

export interface AlbumRef {
  id?: string;
  name: string;
}

export interface Song {
  /** 平台内唯一 ID */
  id: string;
  /** 来源平台 ID，例如插件 source id 或 'local' */
  sourceId: string;
  title: string;
  artists: ArtistCredit[] | string;
  album?: AlbumRef | string;
  durationMs?: number;
  coverUrl?: string;
  /** 1 表示需要会员权限 */
  fee?: number;
  /** 添加到收藏/喜欢列表的 Unix 毫秒时间戳（平台提供时保留） */
  likedAt?: number;
  kind?: 'song' | 'cloud' | 'local';
  /** 插件私有扩展数据，宿主原样保存并在后续回传 */
  data?: Record<string, JSONValue>;
}

export interface Playlist {
  id: string;
  sourceId: string;
  title: string;
  coverUrl?: string;
  trackCount?: number;
  playCount?: number;
  copywriter?: string;
  creatorName?: string;
  creatorAvatarUrl?: string;
  description?: string;
  type?: 'playlist' | 'chart' | 'radio';
  isLiked?: boolean;
  isDaily?: boolean;
  ownerId?: string;
  isOwned?: boolean;
  isSubscribed?: boolean;
  groupId?: string;
  groupName?: string;
  groupOrder?: number;
  data?: Record<string, JSONValue>;
}

export interface Album {
  id: string;
  sourceId: string;
  title: string;
  artists?: ArtistCredit[] | string;
  coverUrl?: string;
  trackCount?: number;
  releaseType?: string;
  releaseDate?: number;
  description?: string;
  company?: string;
}

export interface Artist {
  id: string;
  sourceId: string;
  name: string;
  coverUrl?: string;
  description?: string;
  aliases?: string[];
  songCount?: number;
  albumCount?: number;
}

export interface PageResult<T> {
  items: T[];
  total?: number;
  hasMore?: boolean;
}

export interface AudioSource {
  url: string;
  quality?: Quality | string;
  /** 目录未提供名称时使用的回执标签 */
  qualityLabel?: string;
  /** 实际下发的音频档位，可能低于请求档位 */
  actualQuality?: Quality | string;
  /** 是否为试听片段 */
  isTrial?: boolean;
  trial?: boolean;
  isPreview?: boolean;
  trialDurationMs?: number;
  title?: string;
  format?: string;
  mimeType?: string;
  totalDurationSec?: number;
  bitrateKbps?: number;
  sampleRateHz?: number;
  bitDepth?: number;
  codec?: string;
  /** 码率（单位可为 bps 或 kbps） */
  bitrate?: number;
  /** 文件大小（字节） */
  size?: number;
  durationMs?: number;
  encryption?: { scheme: string; key: string };
  /** 需附带防盗链上游头时由 Bridge 签发的短时代理路径 */
  proxiedUrl?: string;
  /** 解析来源说明（例如平台名或自定义音源名） */
  resolvedBy?: string;
}

export interface QualityOption {
  quality: Quality;
  title?: string;
  restriction?: string;
  actual?: Quality;
  bitrate?: number;
  size?: number;
}

/** 平台声明的单个音质档位描述符（按平台真实能力定义，不强行套用同一枚举） */
export interface SourceQualityDescriptor {
  /** 档位唯一键（兼容 standard/higher/exhigh/lossless/hires/jyeffect/sky/jymaster 或平台自定义键） */
  id: string;
  /** 面向用户的档位名称 */
  label: string;
  /** 副标题或码率/编码说明 */
  detail?: string;
  /** 短徽章文本（如 FLAC / 320k / AAC） */
  badge?: string;
  /** 参考码率（kbps） */
  bitrateKbps?: number;
  /** 是否通常需要平台会员或登录授权 */
  requiresVip?: boolean;
  /** 是否允许点击切换（false 表示只读展示） */
  selectable?: boolean;
}

/** 单曲级可用音质项（由插件 getTrackQualities 或平台默认 profile 推导） */
export interface TrackQualityOption extends SourceQualityDescriptor {
  /** 当前曲目是否可播放该档位 */
  available: boolean;
  /** 不可用时的可读说明 */
  reason?: string;
  /** 平台实际映射档位 */
  actualQuality?: string;
  /** 预估体积（字节） */
  sizeBytes?: number;
}

/** 平台级能力与策略声明（由外部插件在 plugin.json 中声明，宿主按 sourceId 动态驱动 UI） */
export interface SourceProfile {
  /** 该平台真实支持的音质目录（按 UI 展示顺序排列） */
  qualities: SourceQualityDescriptor[];
  /** 平台默认首选音质 ID */
  defaultQuality?: string;
  /** 是否支持多档音质切换（false 表示仅单一固定流） */
  supportsQualitySwitch?: boolean;
  /** 播放策略声明 */
  playback?: {
    /** 严格绑定原来源，禁止默认跨源或 UGC 替换（默认为 true） */
    strictSourceOnly?: boolean;
    /** 是否可能返回官方试听片段 */
    mayReturnTrial?: boolean;
    /** 常见音频格式标识 */
    formats?: string[];
  };
  /** 歌词能力声明 */
  lyrics?: {
    formats: Array<'lrc' | 'yrc' | 'qrc' | 'krc' | 'lrcx' | 'ttml'>;
    supportsTranslation?: boolean;
    supportsRomanization?: boolean;
    supportsWordByWord?: boolean;
    allowCommunityFallback?: boolean;
  };
  /** 发现与分类能力声明 */
  browse?: {
    searchTypes?: Array<'songs' | 'albums' | 'artists' | 'playlists'>;
    sections?: string[];
    categories?: string[];
  };
}

/** 结构化不可播原因码 */
export type PlaybackUnavailableReason =
  | 'vip_required'
  | 'drm_protected'
  | 'copyright_restricted'
  | 'region_locked'
  | 'login_required'
  | 'trial_only'
  | 'quality_unsupported'
  | 'source_not_installed'
  | 'network_error'
  | 'unavailable';

/** 音频解析统一返回契约（向后兼容旧版 audio 字段） */
export interface PlaybackResolveResult {
  status: 'playable' | 'trial_only' | 'unavailable';
  audio?: AudioSource;
  reason?: PlaybackUnavailableReason;
  message?: string;
  sourceId: string;
  sourceName?: string;
  availableQualities?: TrackQualityOption[];
}

/** 单曲音质查询返回契约 */
export interface TrackQualitiesResult {
  sourceId: string;
  sourceName?: string;
  supportsQualitySwitch: boolean;
  defaultQuality?: string;
  qualities: TrackQualityOption[];
  profile?: SourceProfile;
}

export interface LyricsPayload {
  instrumental?: boolean;
  lrc?: string;
  main?: {
    format: 'yrc' | 'qrc' | 'krc' | 'lrcx' | 'ttml';
    text: string;
    encrypted?: boolean;
  };
  translation?: string;
  romanization?: string;
  provider?: string;
}

export interface CommentItem {
  id: string;
  sourceId?: string;
  content: string;
  time: number;
  likedCount?: number;
  liked?: boolean;
  user: {
    id?: number | string;
    nickname: string;
    avatarUrl?: string;
  };
  replyTo?: {
    nickname: string;
    content: string;
  };
}

export interface PlatformProfile {
  userId: string;
  nickname?: string;
  avatarUrl?: string;
  vipType?: number;
}

export type PlayMode = 'sequence' | 'repeat-all' | 'repeat-one' | 'shuffle';

export interface ListeningRecord {
  id: string;
  songKey: string;
  song: Song;
  playedAt: number;
  listenedMs: number;
  completed: boolean;
}

export type PlaylistCoverMimeType = 'image/jpeg' | 'image/png' | 'image/webp';

/** 离线内嵌歌单自选封面（经解码重编码去元数据，不含本机路径，默认不上传服务器） */
export interface PlaylistCoverImage {
  mimeType: PlaylistCoverMimeType;
  width: number;
  height: number;
  dataBase64: string;
}

export interface LocalPlaylist {
  id: string;
  title: string;
  description?: string;
  coverUrl?: string;
  coverImage?: PlaylistCoverImage;
  createdAt: number;
  updatedAt: number;
  songs: Song[];
}

export interface UserPreferences {
  preferredQuality: Quality;
  alwaysHighestQuality: boolean;
  preferSpatialAudio: boolean;
  autoMixEnabled: boolean;
  crossfadeSeconds: number;
  lyricsShowTranslation: boolean;
  lyricsShowRomanization: boolean;
  lyricsFilterMetadata: boolean;
  lyricsFontScale: number;
  themeMode: 'system' | 'dark' | 'light';
  volume: number;
}

export const DEFAULT_PREFERENCES: UserPreferences = {
  preferredQuality: 'lossless',
  alwaysHighestQuality: false,
  preferSpatialAudio: false,
  autoMixEnabled: true,
  crossfadeSeconds: 4,
  lyricsShowTranslation: true,
  lyricsShowRomanization: true,
  lyricsFilterMetadata: false,
  lyricsFontScale: 1,
  themeMode: 'dark',
  volume: 0.85,
};

export interface SyncSnapshot {
  version: 1;
  updatedAt: number;
  deviceId: string;
  likedSongs: Song[];
  playlists: LocalPlaylist[];
  history: ListeningRecord[];
  preferences: UserPreferences;
  pluginSources: string[];
  playbackCheckpoint?: {
    song: Song;
    positionMs: number;
    updatedAt: number;
  };
}

/** 生成歌曲全局唯一键 */
export function getSongKey(song: Pick<Song, 'sourceId' | 'id' | 'kind'>): string {
  const prefix = song.kind === 'cloud' ? 'cloud:' : '';
  return `${song.sourceId}:${prefix}${song.id}`;
}

/** 将歌手数组（兼容字符串数组与对象数组）或字符串格式化为可读文本 */
export function formatArtists(artists?: Array<ArtistCredit | string> | string): string {
  if (!artists) return '未知歌手';
  if (typeof artists === 'string') return artists.trim() || '未知歌手';
  if (!Array.isArray(artists)) return '未知歌手';
  const names = artists
    .map((a) => (typeof a === 'string' ? a.trim() : typeof a?.name === 'string' ? a.name.trim() : ''))
    .filter(Boolean);
  return names.length > 0 ? names.join(' / ') : '未知歌手';
}

/** 获取专辑名称 */
export function formatAlbumName(album?: AlbumRef | string): string {
  if (!album) return '';
  return typeof album === 'string' ? album : (album.name ?? '');
}

/** 将毫秒格式化为 mm:ss 或 hh:mm:ss */
export function formatDuration(ms?: number): string {
  if (!ms || !Number.isFinite(ms) || ms < 0) return '0:00';
  const totalSec = Math.floor(ms / 1000);
  const hours = Math.floor(totalSec / 3600);
  const minutes = Math.floor((totalSec % 3600) / 60);
  const seconds = totalSec % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`;
}

/** 格式化码率数值（自动识别 bps 与 kbps，最多保留 1 位小数） */
export function formatKbps(rawBitrate?: number): string | null {
  if (!rawBitrate || !Number.isFinite(rawBitrate) || rawBitrate <= 0) return null;
  const kbps = rawBitrate > 10000 ? rawBitrate / 1000 : rawBitrate;
  const rounded = Math.round(kbps * 10) / 10;
  const text = Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
  return `${text} kbps`;
}

export function qualityLabelHint(id: string, rawLabel?: string): string | null {
  const label = rawLabel?.trim() ?? '';
  if (!label) return null;
  const trimmedId = id.trim();
  const isAsciiPlaceholder =
    Boolean(trimmedId) &&
    label.toLowerCase() === trimmedId.toLowerCase() &&
    /^[\x00-\x7f]+$/.test(label);
  if (isAsciiPlaceholder) return null;
  if (label.includes('试听') || /trial|preview/i.test(label)) return null;
  return label;
}

/** 优先精确匹配。只有大小写变体唯一时才允许回退，保留插件原始请求键。 */
export function findDeclaredQuality<T extends { id: string }>(rows: readonly T[], id: string): T | undefined {
  const key = id.trim();
  const exact = rows.find((q) => q.id === key);
  if (exact) return exact;
  const matches = rows.filter((q) => q.id.toLowerCase() === key.toLowerCase());
  return matches.length === 1 ? matches[0] : undefined;
}

/** 同一档优先采用插件名称，试听和明确的实际降档保留真实播放状态。 */
export function formatQualityLabel(
  quality: Quality | string,
  options?: {
    actualQuality?: Quality | string;
    isTrial?: boolean;
    bitrate?: number;
    sizeBytes?: number;
    durationMs?: number;
    brandName?: string;
    qualityLabel?: string;
    qualities?: readonly SourceQualityDescriptor[];
  }
): string {
  if (options?.isTrial) {
    return '试听';
  }
  const actualKey = options?.actualQuality?.trim() ?? '';
  const logicalKey = quality.trim();
  const knownActual = getKnownQualityDisplayName(actualKey);
  const knownLogical = getKnownQualityDisplayName(logicalKey);
  const rows = options?.qualities ?? [];
  const logical = findDeclaredQuality(rows, logicalKey);
  const actual = actualKey ? findDeclaredQuality(rows, actualKey) : undefined;
  const declared = qualityLabelHint(logicalKey, logical?.label) ?? qualityLabelHint(logicalKey, options?.brandName);
  const receipt = qualityLabelHint(logicalKey, options?.qualityLabel);
  const fallbackLogical = logicalKey && /[^\x00-\x7f]/.test(logicalKey) ? logicalKey : null;
  const actualName = actual ? qualityLabelHint(actualKey, actual.label) : null;
  const downgrade = knownActual !== knownLogical ? knownActual : null;
  const displayName = actualName ?? downgrade ?? declared ?? receipt ?? knownLogical ?? fallbackLogical ?? '未知音质';

  const direct = formatKbps(options?.bitrate);
  if (direct) return `${displayName} · ${direct}`;

  if (options?.sizeBytes && options?.durationMs && options.durationMs > 1000) {
    const estBps = (options.sizeBytes * 8) / (options.durationMs / 1000);
    const est = formatKbps(estBps);
    if (est) return `${displayName} · 约${est}`;
  }

  return displayName;
}
