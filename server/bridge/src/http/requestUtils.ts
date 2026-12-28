// Bridge HTTP 请求解析、JSON 响应与 SSRF 防护通用工具。

import type http from 'node:http';
import { URL } from 'node:url';

export const CORS_HEADERS: Record<string, string> = {
  'access-control-allow-origin': '*',
  'access-control-allow-methods': 'GET, POST, PUT, PATCH, DELETE, OPTIONS',
  'access-control-allow-headers': 'Content-Type, Range',
};

function extractMappedIpv4(host: string): string | null {
  const dotted = /^(?:::ffff:|(?:0+:){5}ffff:)(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})$/i.exec(host);
  if (dotted?.[1]) return dotted[1];
  const hex = /^(?:::ffff:|(?:0+:){5}ffff:)([0-9a-f]{1,4}):([0-9a-f]{1,4})$/i.exec(host);
  if (!hex?.[1] || !hex[2]) return null;
  const hi = Number.parseInt(hex[1], 16);
  const lo = Number.parseInt(hex[2], 16);
  return `${(hi >> 8) & 0xff}.${hi & 0xff}.${(lo >> 8) & 0xff}.${lo & 0xff}`;
}

function isUnsafeIpv4(ip: string): boolean {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(ip);
  if (!m) return false;
  const [a, b, c, d] = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4])];
  if (a > 255 || b > 255 || c > 255 || d > 255) return true;
  return (
    a === 0 ||
    a === 10 ||
    a === 127 ||
    (a === 100 && b >= 64 && b <= 127) ||
    (a === 169 && b === 254) ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    (a === 198 && (b === 18 || b === 19)) ||
    a >= 224
  );
}

/** 判断目标地址是否为本机回环地址 */
export function isLoopbackUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return false;
    const h = u.hostname.replace(/^\[|\]$/g, '').replace(/\.+$/, '').toLowerCase();
    const mapped = extractMappedIpv4(h);
    if (mapped) return mapped.startsWith('127.') || mapped === '0.0.0.0';
    return h === 'localhost' || h.endsWith('.localhost') || h === '::1' || h === '0.0.0.0' || h.startsWith('127.');
  } catch {
    return false;
  }
}

/** 拦截明显的内网/环回/保留段及 IPv4-mapped IPv6 SSRF 地址 */
export function isSafeExternalUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return false;
    const h = u.hostname.replace(/^\[|\]$/g, '').replace(/\.+$/, '').toLowerCase();
    const mapped = extractMappedIpv4(h);
    if (mapped) return !isUnsafeIpv4(mapped);
    if (isUnsafeIpv4(h)) return false;
    if (
      !h ||
      h === 'localhost' ||
      h.endsWith('.localhost') ||
      h.startsWith('localhost.') ||
      h.endsWith('.local') ||
      h.endsWith('.internal') ||
      h === '::' ||
      h === '::1' ||
      /^(fc|fd|fe[89ab])[0-9a-f]{0,2}:/i.test(h)
    ) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

/** 手动跟踪 30x 重定向并在每一跳强制校验协议、无凭据与安全目标地址（防重定向 SSRF）。 */
export async function fetchWithSafeRedirects(
  initialUrl: string,
  isAllowed: (url: string) => boolean,
  timeoutMs: number,
  maxHops = 5
): Promise<Response> {
  let current = initialUrl;
  for (let hop = 0; hop <= maxHops; hop++) {
    const parsed = new URL(current);
    if ((parsed.protocol !== 'http:' && parsed.protocol !== 'https:') || parsed.username || parsed.password || !isAllowed(current)) {
      throw new Error('不允许访问内网或受限地址（SSRF 防护）');
    }
    const res = await fetch(current, { redirect: 'manual', signal: AbortSignal.timeout(timeoutMs) });
    if (res.status >= 300 && res.status < 400) {
      const loc = res.headers.get('location')?.trim();
      if (!loc) return res;
      if (hop >= maxHops) throw new Error('重定向次数过多，已拒绝请求');
      const next = new URL(loc, parsed);
      if ((next.protocol !== 'http:' && next.protocol !== 'https:') || next.username || next.password || !isAllowed(next.toString())) {
        throw new Error('重定向目标地址不允许（SSRF 防护）');
      }
      current = next.toString();
      continue;
    }
    return res;
  }
  throw new Error('重定向次数过多，已拒绝请求');
}

export async function readBody(req: http.IncomingMessage, maxBytes = 25 * 1024 * 1024): Promise<Buffer> {
  const chunks: Buffer[] = [];
  let total = 0;
  for await (const chunk of req) {
    const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    total += buf.length;
    if (total > maxBytes) throw new Error('请求体超过大小限制');
    chunks.push(buf);
  }
  return Buffer.concat(chunks);
}

export async function readJson<T = Record<string, unknown>>(req: http.IncomingMessage): Promise<T> {
  const buf = await readBody(req);
  if (buf.length === 0) return {} as T;
  return JSON.parse(buf.toString('utf8')) as T;
}

export function sendJson(res: http.ServerResponse, status: number, payload: unknown): void {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    ...CORS_HEADERS,
  });
  res.end(body);
}

export function sendCorsPreflight(res: http.ServerResponse): void {
  res.writeHead(204, CORS_HEADERS);
  res.end();
}
