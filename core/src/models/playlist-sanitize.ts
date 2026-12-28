// 全端统一歌单 JSON 敏感键过滤、URL userinfo/签名查询拦截、递归路径清洗与体积/深度防护工具。

import type { JSONValue } from './music.js';

export const PLAYLIST_EXCHANGE_MAX_BYTES = 16 * 1024 * 1024;
export const PLAYLIST_EXCHANGE_MAX_DEPTH = 64;

const SENSITIVE_KEY_EXACT = new Set([
  'cookie', 'cookies', 'setcookie', 'authorization', 'auth', 'authkey', 'bearer', 'credential',
  'credentials', 'password', 'passwd', 'secret', 'session', 'sessionid', 'sid', 'headers',
  'ticket', 'token', 'accesstoken', 'refreshtoken', 'idtoken', 'authtoken', 'csrf', 'csrftoken',
  'apikey', 'privatekey', 'proxypassword', 'proxyusername', 'proxy', 'proxyhost', 'proxyport',
  'proxyurl', 'url', 'audiourl', 'streamurl', 'playurl', 'downloadurl', 'previewurl', 'proxiedurl',
  'mediaurl', 'signedurl', 'src', 'uri', 'audio', 'audiodata', 'audiobase64', 'blob', 'bytes',
  'encryption', 'localpath', 'localuri', 'locallrcpath', 'filepath', 'fullpath', 'abspath',
  'realpath', 'fspath', 'temppath', 'cachepath', 'lrcpath', 'lyricpath', 'path', 'dir', 'folder',
  'directory', 'filename', 'file', 'sig', 'sign', 'signature', 'vkey', 'hmac', 'mac', 'digest',
  'jwt', 'policy', 'expires', 'expire', 'wssecret', 'wstime', 'hdnts', 'hdnea', 'uin', 'guid',
  'referer', 'referrer', 'coverreferer', 'origin', 'useragent', 'oauth', 'nonce', 'key',
  'ossaccesskeyid', 'qsignature', 'qkeytime', 'qak', 'xamzsignature', 'xamzcredential',
  'xamzsecuritytoken', 'xamzdate', 'xamzexpires', 'xgoogsignature', 'xgoogcredential',
]);

const SENSITIVE_QUERY_EXACT = new Set([
  'sig', 'sign', 'signature', 'vkey', 'ticket', 'token', 'accesstoken', 'refreshtoken',
  'idtoken', 'authtoken', 'auth', 'authkey', 'key', 'apikey', 'secret', 'cookie', 'cookies',
  'setcookie', 'session', 'sessionid', 'sid', 'password', 'passwd', 'credential', 'credentials',
  'policy', 'expires', 'expire', 'hmac', 'mac', 'digest', 'jwt', 'bearer', 'csrf', 'csrftoken',
  'ossaccesskeyid', 'xamzsignature', 'xamzcredential', 'xamzsecuritytoken', 'xamzdate',
  'xamzexpires', 'xgoogsignature', 'xgoogcredential', 'qsignature', 'qkeytime', 'qak',
  'wssecret', 'wstime', 'hdnts', 'hdnea', 'uin', 'guid', 'authorization', 'proxy', 'oauth',
  'nonce',
]);

const JWT_RE = /\beyJ[A-Za-z0-9_-]{4,}\.eyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\b/;
const WIN_DRIVE_PATH_RE = /^[a-zA-Z]:[\\/]/;
const UNIX_ABS_PATH_RE =
  /^\/(?:Users|home|storage|data|sdcard|var|tmp|etc|mnt|opt|private|Volumes|proc|sys|root|Library|System|Applications)\//i;
const AUDIO_EXT_RE = /\.(?:mp3|flac|m4a|wav|ogg|aac|wma|m3u8|mpd)(?:$|[?#])/i;

function normalizeKeyToken(key: string): string {
  return key.replace(/[^a-zA-Z0-9]/g, '').toLowerCase();
}

function isSensitiveKey(key: string): boolean {
  const norm = normalizeKeyToken(key);
  if (SENSITIVE_KEY_EXACT.has(norm)) return true;
  return (
    norm.startsWith('xamz') ||
    norm.startsWith('xgoog') ||
    norm.startsWith('qsign') ||
    norm.endsWith('cookie') ||
    norm.endsWith('cookies') ||
    norm.endsWith('password') ||
    norm.endsWith('secret') ||
    norm.endsWith('token') ||
    norm.endsWith('signature') ||
    norm.endsWith('authkey') ||
    norm.endsWith('path') ||
    norm.endsWith('uri')
  );
}

function isSensitiveQueryKey(key: string): boolean {
  const norm = normalizeKeyToken(key);
  if (SENSITIVE_QUERY_EXACT.has(norm)) return true;
  return (
    norm.startsWith('xamz') ||
    norm.startsWith('xgoog') ||
    norm.startsWith('qsign') ||
    norm.startsWith('oss') ||
    norm.endsWith('cookie') ||
    norm.endsWith('cookies') ||
    norm.endsWith('token') ||
    norm.endsWith('secret') ||
    norm.endsWith('password') ||
    norm.endsWith('signature') ||
    norm.endsWith('authkey')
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

function safeDecodePercent(raw: string): string {
  try {
    return decodeURIComponent(raw.replace(/\+/g, ' '));
  } catch {
    return raw;
  }
}

function hasSensitiveParams(rawParams: string): boolean {
  const cleaned = rawParams.replace(/^[?#]/, '');
  if (!cleaned) return false;
  for (const part of cleaned.split('&')) {
    if (!part) continue;
    const eq = part.indexOf('=');
    const rawKey = eq >= 0 ? part.slice(0, eq) : part;
    const rawVal = eq >= 0 ? part.slice(eq + 1) : '';
    const key = safeDecodePercent(rawKey);
    const val = safeDecodePercent(rawVal);
    if (isSensitiveQueryKey(key)) return true;
    if (hasSensitiveTextMarker(val)) return true;
  }
  return false;
}

function hasSensitiveTextMarker(value: string): boolean {
  const lower = value.toLowerCase();
  if (
    lower.includes('bearer ') ||
    lower.includes('basic ') ||
    lower.includes('ticket=') ||
    lower.includes('cookie=') ||
    lower.includes('access_token=') ||
    lower.includes('refresh_token=') ||
    lower.includes('authorization=') ||
    lower.includes('x-amz-signature=') ||
    lower.includes('x-goog-signature=') ||
    lower.includes('ossaccesskeyid=') ||
    lower.includes('wssecret=') ||
    lower.includes('hdnts=') ||
    lower.includes('hdnea=') ||
    lower.includes('vkey=') ||
    lower.includes('auth_key=') ||
    lower.includes('/api/proxy/')
  ) {
    return true;
  }
  return JWT_RE.test(value);
}

function looksLikeLocalPath(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  const lower = trimmed.toLowerCase();
  if (
    lower.startsWith('file://') ||
    lower.startsWith('content://') ||
    lower.startsWith('blob:') ||
    lower.startsWith('data:audio/') ||
    lower.startsWith('data:application/')
  ) {
    return true;
  }
  if (WIN_DRIVE_PATH_RE.test(trimmed) || trimmed.startsWith('\\\\') || trimmed.startsWith('~/')) {
    return true;
  }
  if (UNIX_ABS_PATH_RE.test(trimmed)) return true;
  if (trimmed.includes('../') || trimmed.includes('..\\')) return true;
  return false;
}

/** 仅允许无 userinfo、无敏感查询/签名、无代理路径的纯净公网 HTTP(S) 链接。 */
export function sanitizePortableCoverUrl(raw: unknown): string | undefined {
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 2048 || trimmed.includes('\\') || hasControlChars(trimmed)) {
    return undefined;
  }
  if (!/^https?:\/\//i.test(trimmed)) return undefined;
  const schemeEnd = trimmed.indexOf('://');
  const afterScheme = trimmed.slice(schemeEnd + 3);
  const authorityEnd = afterScheme.search(/[/?#]/);
  const rawAuthority = authorityEnd >= 0 ? afterScheme.slice(0, authorityEnd) : afterScheme;
  if (!rawAuthority || rawAuthority.includes('@') || rawAuthority.toLowerCase().includes('%40')) {
    return undefined;
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return undefined;
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return undefined;
  if (!parsed.hostname || parsed.username || parsed.password) return undefined;
  const decodedPath = safeDecodePercent(parsed.pathname);
  const lowerPath = decodedPath.toLowerCase();
  if (
    lowerPath.includes('/api/proxy/') ||
    lowerPath.includes(';jsessionid=') ||
    lowerPath.includes(';token=') ||
    /\/(?:sig|signature|token|ticket)\//i.test(lowerPath) ||
    hasSensitiveTextMarker(decodedPath)
  ) {
    return undefined;
  }
  if (hasSensitiveParams(parsed.search) || hasSensitiveParams(parsed.hash)) return undefined;
  if (hasSensitiveTextMarker(trimmed)) return undefined;
  return trimmed;
}

function isSensitiveStringValue(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  if (looksLikeLocalPath(trimmed) || hasSensitiveTextMarker(trimmed)) return true;
  if (/^https?:\/\//i.test(trimmed)) {
    if (AUDIO_EXT_RE.test(trimmed)) return true;
    if (!sanitizePortableCoverUrl(trimmed)) return true;
  }
  return false;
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
    return arr.length > 0 ? arr : undefined;
  }
  if (typeof raw === 'object') {
    const obj: Record<string, JSONValue> = {};
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (isSensitiveKey(k)) continue;
      const cleaned = sanitizeJsonValue(v, depth + 1);
      if (cleaned !== undefined) obj[k] = cleaned;
    }
    return Object.keys(obj).length > 0 ? obj : undefined;
  }
  return undefined;
}

/** 递归清洗扩展字段，严格剔除凭据、签名链接、音频载荷与本机路径，并移除清洗后变空的子对象。 */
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

/** 在 JSON.parse 前拦截要求严格整数的字段使用浮点字面量（如 1.0、64.0、1e0），与原生五端保持一致。 */
export function assertStrictIntegerJsonFields(raw: string): void {
  const strictKeys = new Set(['schemaversion', 'version', 'exportedat', 'width', 'height', 'id']);
  let i = 0;
  const len = raw.length;
  while (i < len) {
    if (raw[i] !== '"') {
      i += 1;
      continue;
    }
    const start = i++;
    let escaped = false;
    while (i < len) {
      const c = raw[i++]!;
      if (escaped) escaped = false;
      else if (c === '\\') escaped = true;
      else if (c === '"') break;
    }
    const key = raw.slice(start + 1, i - 1).toLowerCase();
    if (!strictKeys.has(key)) continue;
    let j = i;
    while (j < len && /\s/.test(raw[j]!)) j += 1;
    if (j >= len || raw[j] !== ':') continue;
    j += 1;
    while (j < len && /\s/.test(raw[j]!)) j += 1;
    if (j >= len || (raw[j] !== '-' && (raw[j]! < '0' || raw[j]! > '9'))) continue;
    if (raw[j] === '-') j += 1;
    const digitStart = j;
    while (j < len && raw[j]! >= '0' && raw[j]! <= '9') j += 1;
    if (j > digitStart && j < len && (raw[j] === '.' || raw[j] === 'e' || raw[j] === 'E')) {
      throw new Error(`字段 ${raw.slice(start + 1, i - 1)} 必须为严格整数，不允许浮点字面量`);
    }
  }
}

/** 在 JSON.parse 前将未加引号的整数型 id 字段转为精确字符串，避免超过 2^53 的大整数丢失精度。 */
export function quoteLargeIntegerIdFields(raw: string): string {
  const idKeys = new Set(['id', 'albumid', 'artistid']);
  let out = '';
  let i = 0;
  const len = raw.length;
  while (i < len) {
    const ch = raw[i]!;
    if (ch !== '"') {
      out += ch;
      i += 1;
      continue;
    }
    const start = i;
    i += 1;
    let escaped = false;
    while (i < len) {
      const c = raw[i]!;
      i += 1;
      if (escaped) {
        escaped = false;
      } else if (c === '\\') {
        escaped = true;
      } else if (c === '"') {
        break;
      }
    }
    const token = raw.slice(start, i);
    out += token;
    const keyLower = token.slice(1, -1).toLowerCase();
    if (!idKeys.has(keyLower)) continue;
    let j = i;
    while (j < len && /\s/.test(raw[j]!)) j += 1;
    if (raw[j] !== ':') continue;
    j += 1;
    while (j < len && /\s/.test(raw[j]!)) j += 1;
    const numStart = j;
    if (raw[j] === '-') j += 1;
    const digitStart = j;
    while (j < len && raw[j]! >= '0' && raw[j]! <= '9') j += 1;
    if (j > digitStart && raw[j] !== '.' && raw[j] !== 'e' && raw[j] !== 'E') {
      out += raw.slice(i, numStart) + '"' + raw.slice(numStart, j) + '"';
      i = j;
    }
  }
  return out;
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
