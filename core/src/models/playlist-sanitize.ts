// 全端统一歌单 JSON 敏感键过滤、安全封面校验与原始文本体积/深度防护工具。

import type { JSONValue } from './music.js';

export const PLAYLIST_EXCHANGE_MAX_BYTES = 16 * 1024 * 1024;
export const PLAYLIST_EXCHANGE_MAX_DEPTH = 64;

const SENSITIVE_KEY_EXACT = new Set([
  'cookie',
  'cookies',
  'setcookie',
  'authorization',
  'auth',
  'bearer',
  'credential',
  'credentials',
  'password',
  'passwd',
  'secret',
  'session',
  'sessionid',
  'headers',
  'ticket',
  'token',
  'accesstoken',
  'refreshtoken',
  'authtoken',
  'csrftoken',
  'apikey',
  'privatekey',
  'proxypassword',
  'proxyusername',
  'url',
  'audiourl',
  'streamurl',
  'playurl',
  'proxiedurl',
  'audio',
  'audiodata',
  'audiobase64',
  'blob',
  'bytes',
  'encryption',
  'localpath',
  'localuri',
  'locallrcpath',
  'filepath',
  'path',
]);

function isSensitiveKey(key: string): boolean {
  const norm = key.replace(/[^a-zA-Z0-9]/g, '').toLowerCase();
  if (SENSITIVE_KEY_EXACT.has(norm)) return true;
  return (
    norm.endsWith('cookie') ||
    norm.endsWith('cookies') ||
    norm.endsWith('password') ||
    norm.endsWith('secret') ||
    norm.endsWith('accesstoken') ||
    norm.endsWith('refreshtoken')
  );
}

export function hasControlChars(text: string): boolean {
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) return true;
  }
  return false;
}

export function cleanText(raw: unknown, maxLen: number): string {
  if (typeof raw !== 'string') return '';
  let out = '';
  for (let i = 0; i < raw.length && out.length < maxLen; i++) {
    const code = raw.charCodeAt(i);
    if (code >= 0x20 && code !== 0x7f) out += raw[i];
  }
  return out.trim();
}

function isSensitiveStringValue(value: string): boolean {
  const lower = value.toLowerCase();
  return (
    lower.includes('bearer ') ||
    lower.includes('ticket=') ||
    lower.includes('cookie=') ||
    lower.includes('access_token=') ||
    lower.includes('authorization=') ||
    lower.startsWith('data:audio/') ||
    lower.startsWith('file://') ||
    lower.startsWith('content://')
  );
}

/** 仅允许纯净公网 HTTP(S) 封面链接，拒绝本地路径、代理路径或含凭据参数的 URL。 */
export function sanitizePortableCoverUrl(raw: unknown): string | undefined {
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 2048 || trimmed.includes('\\') || hasControlChars(trimmed)) {
    return undefined;
  }
  if (!/^https?:\/\//i.test(trimmed) || isSensitiveStringValue(trimmed)) return undefined;
  return trimmed;
}

function sanitizeJsonValue(raw: unknown, depth: number): JSONValue | undefined {
  if (depth > 12 || raw === undefined) return undefined;
  if (raw === null || typeof raw === 'boolean') return raw;
  if (typeof raw === 'number') return Number.isFinite(raw) ? raw : undefined;
  if (typeof raw === 'string') {
    return raw.length <= 4096 && !isSensitiveStringValue(raw) ? raw : undefined;
  }
  if (Array.isArray(raw)) {
    const arr: JSONValue[] = [];
    for (const item of raw) {
      const cleaned = sanitizeJsonValue(item, depth + 1);
      if (cleaned !== undefined) arr.push(cleaned);
    }
    return arr;
  }
  if (typeof raw === 'object') {
    const obj: Record<string, JSONValue> = {};
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (isSensitiveKey(k)) continue;
      const cleaned = sanitizeJsonValue(v, depth + 1);
      if (cleaned !== undefined) obj[k] = cleaned;
    }
    return obj;
  }
  return undefined;
}

/** 递归清洗扩展字段，严格剔除凭据、音频载荷与本机路径。 */
export function sanitizePortableData(raw: unknown, depth = 0): Record<string, JSONValue> | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw) || depth > 12) return undefined;
  const result: Record<string, JSONValue> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (isSensitiveKey(k)) continue;
    const cleaned = sanitizeJsonValue(v, depth + 1);
    if (cleaned !== undefined) result[k] = cleaned;
  }
  return Object.keys(result).length > 0 ? result : undefined;
}

export function checkPlaylistRawLimits(raw: string): string {
  const byteLen = new TextEncoder().encode(raw).length;
  if (byteLen > PLAYLIST_EXCHANGE_MAX_BYTES) {
    throw new Error('歌单 JSON 文件超过 16 MB 限制');
  }
  const stripped = raw.startsWith('\uFEFF') ? raw.slice(1) : raw;
  let depth = 0;
  let quoted = false;
  let escaped = false;
  for (let i = 0; i < stripped.length; i++) {
    const ch = stripped[i]!;
    if (escaped) {
      escaped = false;
    } else if (quoted && ch === '\\') {
      escaped = true;
    } else if (ch === '"') {
      quoted = !quoted;
    } else if (!quoted) {
      if (ch === '{' || ch === '[') {
        depth += 1;
        if (depth > PLAYLIST_EXCHANGE_MAX_DEPTH) {
          throw new Error('JSON 嵌套深度超过安全上限');
        }
      } else if (ch === '}' || ch === ']') {
        depth -= 1;
        if (depth < 0) throw new Error('JSON 括号不匹配');
      }
    }
  }
  if (depth !== 0 || quoted) throw new Error('JSON 结构不完整');
  return stripped;
}
