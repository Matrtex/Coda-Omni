// .codaplugin（格式 1）与洛雪自定义音源协议类型定义与清单校验

import type { CommentItem, SourceProfile } from '../models/music.js';

export type LocalizedText = string | Record<string, string>;

export type CapabilityID =
  | 'search@1'
  | 'songs@1'
  | 'playback.audio@1'
  | 'reports@1'
  | 'lyrics@1'
  | 'auth@1'
  | 'library@1'
  | 'catalog@1'
  | 'recommendations@1'
  | 'explore@1'
  | 'mutations@1'
  | 'covers@1'
  | 'coda.home@1'
  | 'coda.charts@1'
  | 'coda.browse@1'
  | 'comments@1'
  | 'coda.comments@1'
  | 'coda.cloud@1'
  | 'coda.stats@1'
  | 'coda.settingsSync@1';

export interface PostCommentRequest {
  trackId: string;
  content: string;
  replyToCommentId?: string;
}

export type PostCommentResult =
  | CommentItem
  | { ok: false; code: 'login_required' | 'account_changed' | 'comment_unsupported' | 'comment_failed' };

/** 两种评论读取协议共用的可选写入方法。 */
export interface CommentCapability {
  postComment?(request: PostCommentRequest): PostCommentResult | Promise<PostCommentResult>;
}

export interface TrackCommentsPage {
  sourceId: string;
  trackId: string;
  matchedSourceId?: string;
  items: CommentItem[];
  total?: number;
  hasMore?: boolean;
  supported: boolean;
  canPostComment: boolean;
}

export type PluginPermission = 'net' | 'storage' | 'secrets' | 'ui.web' | 'files.pick';

export interface PluginSourceManifest {
  id: string;
  name: LocalizedText;
  shortName?: LocalizedText;
  mark?: {
    glyph?: string;
    image?: string;
    palette?: [string, string, string, string];
  };
  requires: CapabilityID[];
  enableNotice?: LocalizedText;
  /** 平台级音质、歌词、分类与播放策略声明 */
  profile?: SourceProfile;
}

export interface PluginManifest {
  coda: 1;
  id: string;
  name: LocalizedText;
  version: string;
  author?: string;
  description?: LocalizedText;
  order?: number;
  main: string;
  host?: string;
  locales?: string;
  assets?: string;
  permissions?: PluginPermission[];
  hosts?: string[];
  secrets?: string[];
  sources: PluginSourceManifest[];
  legacy?: Record<string, { keychain?: string[] }>;
  updateURL?: string;
  repository?: string;
  bugs?: string;
}

/** 插件三态：启用 / 仅用于音频换源匹配 / 停用 */
export type PluginEnableMode = 'enabled' | 'match-only' | 'disabled';

export interface InstalledPluginRecord {
  id: string;
  manifest: PluginManifest;
  mode: PluginEnableMode;
  installedAt: number;
  sha256: string;
  directory: string;
  isDevFolder?: boolean;
  active: boolean;
  lastError?: string;
  registeredSources: Array<{
    id: string;
    name: string;
    shortName: string;
    capabilities: string[];
    palette?: [string, string, string, string];
    glyph?: string;
    profile?: SourceProfile;
  }>;
}

export interface PluginRepoItem {
  id: string;
  name: string;
  version: string;
  description?: string;
  author?: string;
  url: string;
  sha256?: string;
  /** 可选：目录声明的最低兼容版本；本机版本低于此值时视为必要强制更新 */
  minVersion?: string;
  /** 可选：目录显式声明该插件或版本为必要项 */
  required?: boolean;
  /** 可选：目录显式声明该版本需强制更新；已安装插件存在更高版本时默认自动强制更新 */
  forceUpdate?: boolean;
  /** 可选：面向用户的更新说明 */
  updateMessage?: string;
  installed?: boolean;
  installedVersion?: string;
  updateAvailable?: boolean;
  belowMinVersion?: boolean;
}

export interface PluginRepoFeed {
  name: string;
  url: string;
  plugins: PluginRepoItem[];
  fetchedAt: number;
}

export type PluginForceUpdateState = 'idle' | 'checking' | 'updating' | 'up_to_date' | 'failed';

export type PluginForceUpdateItemStatus = 'pending' | 'updating' | 'updated' | 'failed';

export interface PluginForceUpdateItem {
  id: string;
  name: string;
  currentVersion: string;
  targetVersion: string;
  minVersion?: string;
  required: boolean;
  forceUpdate: boolean;
  status: PluginForceUpdateItemStatus;
  error?: string;
  attempts: number;
}

export interface PluginForceUpdateStatus {
  state: PluginForceUpdateState;
  blocking: boolean;
  revision: number;
  message: string;
  total: number;
  completed: number;
  failedCount: number;
  inFlightIds: string[];
  updatedIds: string[];
  lastCheckedAt?: number;
  lastUpdatedAt?: number;
  items: PluginForceUpdateItem[];
}

/** 严格解析语义化版本号数字段，拒绝空段或非数字段。 */
export function parseSemverSegments(raw: string | undefined | null): number[] | null {
  if (typeof raw !== 'string') return null;
  const trimmed = raw.trim();
  const stripped = trimmed.startsWith('v') || trimmed.startsWith('V') ? trimmed.slice(1) : trimmed;
  const core = stripped.split(/[-+]/, 1)[0] ?? '';
  if (!core) return null;
  const parts = core.split('.');
  const out: number[] = [];
  for (const seg of parts) {
    if (!seg || !/^\d+$/.test(seg)) return null;
    const val = Number(seg);
    if (!Number.isSafeInteger(val)) return null;
    out.push(val);
  }
  return out.length > 0 ? out : null;
}

/** 仅当远端版本严格高于本地版本时返回 true；任一版本非法返回 false。 */
export function isNewerSemver(remote: string | undefined | null, local: string | undefined | null): boolean {
  const r = parseSemverSegments(remote);
  const l = parseSemverSegments(local);
  if (!r || !l) return false;
  const len = Math.max(r.length, l.length);
  for (let i = 0; i < len; i++) {
    const rv = r[i] ?? 0;
    const lv = l[i] ?? 0;
    if (rv !== lv) return rv > lv;
  }
  return false;
}

/**
 * 评估已安装插件与目录条目的强制更新策略（全端共享单一基准）：
 * 凡目录存在更高版本、显式标记 forceUpdate/required 或低于 minVersion，均触发自动强制更新。
 */
export function evaluatePluginForceUpdate(
  item: Pick<PluginRepoItem, 'version' | 'minVersion' | 'required' | 'forceUpdate'>,
  installedVersion: string | undefined | null,
  stale = false
): {
  updateAvailable: boolean;
  belowMinVersion: boolean;
  required: boolean;
  forceUpdate: boolean;
} {
  if (stale || !installedVersion || !installedVersion.trim()) {
    return { updateAvailable: false, belowMinVersion: false, required: false, forceUpdate: false };
  }
  const updateAvailable = isNewerSemver(item.version, installedVersion);
  const belowMinVersion = Boolean(item.minVersion && isNewerSemver(item.minVersion, installedVersion));
  const explicitMandatory = Boolean(item.forceUpdate || item.required || belowMinVersion);
  const forceUpdate = updateAvailable || belowMinVersion;
  return {
    updateAvailable,
    belowMinVersion,
    required: forceUpdate && (explicitMandatory || updateAvailable),
    forceUpdate,
  };
}

export interface CustomLxSourceRecord {
  id: string;
  name: string;
  description?: string;
  version?: string;
  author?: string;
  enabled: boolean;
  supportedPlatforms: string[];
  installedAt: number;
  lastError?: string;
}

export interface PluginLogEntry {
  timestamp: number;
  pluginId: string;
  level: 'debug' | 'info' | 'warn' | 'error';
  message: string;
}

/** 标准化音源错误 */
export class SourceError extends Error {
  public readonly code: string;
  public readonly details?: unknown;

  constructor(code: string, message?: string, details?: unknown) {
    super(message || code);
    this.name = 'SourceError';
    this.code = code;
    this.details = details;
  }
}

/** 按语言解析多语言文本 */
export function resolveLocalizedText(text: LocalizedText | undefined, lang = 'zh-Hans'): string {
  if (!text) return '';
  if (typeof text === 'string') return text;
  if (text[lang]) return text[lang]!;
  const prefix = lang.split('-')[0] ?? 'zh';
  for (const [k, v] of Object.entries(text)) {
    if (k.toLowerCase().startsWith(prefix.toLowerCase())) return v;
  }
  return text['zh-Hans'] ?? text['zh'] ?? text['en'] ?? Object.values(text)[0] ?? '';
}

const PLUGIN_ID_RE = /^[a-z0-9-]+$/;
const SOURCE_ID_RE = /^[a-z0-9._-]{1,64}$/;

/** 严格校验 plugin.json 格式是否符合 .codaplugin 格式 1 */
export function validatePluginManifest(raw: unknown): {
  valid: boolean;
  manifest?: PluginManifest;
  errors: string[];
} {
  const errors: string[] = [];
  if (!raw || typeof raw !== 'object') {
    return { valid: false, errors: ['plugin.json 必须是一个 JSON 对象'] };
  }
  const obj = raw as Record<string, unknown>;

  if (obj.coda !== 1) errors.push('字段 coda 必须等于 1');
  if (typeof obj.id !== 'string' || !PLUGIN_ID_RE.test(obj.id)) {
    errors.push('字段 id 必须为仅含小写字母、数字与连字符的字符串');
  }
  if (!obj.name || (typeof obj.name !== 'string' && typeof obj.name !== 'object')) {
    errors.push('字段 name 不能为空');
  }
  if (typeof obj.version !== 'string' || !obj.version.trim()) {
    errors.push('字段 version 必须为非空字符串');
  }
  if (typeof obj.main !== 'string' || !obj.main.endsWith('.js') || obj.main.includes('..')) {
    errors.push('字段 main 必须是安全的相对 .js 入口路径');
  }
  if (!Array.isArray(obj.sources) || obj.sources.length === 0) {
    errors.push('字段 sources 必须是非空数组');
  } else {
    for (const [idx, s] of obj.sources.entries()) {
      if (!s || typeof s !== 'object') {
        errors.push(`sources[${idx}] 必须是对象`);
        continue;
      }
      const src = s as Record<string, unknown>;
      if (typeof src.id !== 'string' || !SOURCE_ID_RE.test(src.id)) {
        errors.push(`sources[${idx}].id 格式非法`);
      }
      if (!Array.isArray(src.requires)) {
        errors.push(`sources[${idx}].requires 必须是数组`);
      }
    }
  }

  if (errors.length > 0) {
    return { valid: false, errors };
  }

  return {
    valid: true,
    manifest: obj as unknown as PluginManifest,
    errors: [],
  };
}
