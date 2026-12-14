// .codaplugin 宿主 API 实现：加密、编解码、Cookie 罐与 hosts 白名单校验

import crypto from 'node:crypto';
import zlib from 'node:zlib';
import { URL } from 'node:url';

export type BytesLike =
  | Uint8Array
  | ArrayBuffer
  | string
  | number[]
  | { base64: string }
  | { hex: string };

export interface PluginCookie {
  name: string;
  value: string;
  domain: string;
  path?: string;
  expires?: number;
}

/** 将 BytesLike 统一转为 Buffer */
export function toBuffer(input: BytesLike): Buffer {
  if (Buffer.isBuffer(input)) return input;
  if (input instanceof Uint8Array) return Buffer.from(input.buffer, input.byteOffset, input.byteLength);
  if (input instanceof ArrayBuffer) return Buffer.from(input);
  if (typeof input === 'string') return Buffer.from(input, 'utf8');
  if (Array.isArray(input)) return Buffer.from(input);
  if (input && typeof input === 'object') {
    if ('base64' in input && typeof input.base64 === 'string') {
      return Buffer.from(input.base64, 'base64');
    }
    if ('hex' in input && typeof input.hex === 'string') {
      return Buffer.from(input.hex, 'hex');
    }
  }
  return Buffer.alloc(0);
}

/** 按插件请求的输出编码格式返回结果 */
function formatOutput(buf: Buffer, encoding?: 'bytes' | 'hex' | 'base64' | 'utf8'): unknown {
  if (!encoding || encoding === 'bytes') return new Uint8Array(buf);
  if (encoding === 'hex') return buf.toString('hex');
  if (encoding === 'base64') return buf.toString('base64');
  if (encoding === 'utf8') return buf.toString('utf8');
  return new Uint8Array(buf);
}

/** 校验目标 URL 是否符合 plugin.json 的 hosts 白名单 */
export function isHostAllowed(urlStr: string, allowedHosts?: string[]): boolean {
  if (!allowedHosts || allowedHosts.length === 0) return false;
  let hostname: string;
  try {
    const parsed = new URL(urlStr);
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return false;
    hostname = parsed.hostname.toLowerCase();
  } catch {
    return false;
  }

  for (const rawPattern of allowedHosts) {
    const pattern = rawPattern.trim().toLowerCase();
    if (!pattern) continue;
    if (pattern === '*') return true;
    if (pattern.startsWith('*.')) {
      const suffix = pattern.slice(2);
      if (hostname === suffix || hostname.endsWith('.' + suffix)) return true;
    } else if (hostname === pattern) {
      return true;
    }
  }
  return false;
}

/** 独立插件 Cookie 罐 */
export class PluginCookieJar {
  private cookies: PluginCookie[] = [];

  constructor(initial?: PluginCookie[]) {
    if (Array.isArray(initial)) this.cookies = [...initial];
  }

  public dump(): PluginCookie[] {
    this.pruneExpired();
    return [...this.cookies];
  }

  private pruneExpired(): void {
    const now = Date.now();
    this.cookies = this.cookies.filter((c) => !c.expires || c.expires > now);
  }

  public list(domain?: string): PluginCookie[] {
    this.pruneExpired();
    if (!domain) return [...this.cookies];
    const target = domain.toLowerCase().replace(/^\./, '');
    return this.cookies.filter((c) => {
      const cd = c.domain.toLowerCase().replace(/^\./, '');
      return target === cd || target.endsWith('.' + cd) || cd.endsWith('.' + target);
    });
  }

  public get(name: string, domain?: string): PluginCookie | null {
    const matches = this.list(domain);
    return matches.find((c) => c.name === name) ?? null;
  }

  public set(cookie: PluginCookie): void {
    const domain = cookie.domain.toLowerCase();
    const cookiePath = cookie.path || '/';
    const idx = this.cookies.findIndex(
      (c) => c.name === cookie.name && c.domain.toLowerCase() === domain && (c.path || '/') === cookiePath
    );
    const normalized: PluginCookie = { ...cookie, domain, path: cookiePath };
    if (idx >= 0) {
      this.cookies[idx] = normalized;
    } else {
      this.cookies.push(normalized);
    }
  }

  public remove(name?: string, domain?: string): void {
    if (!name && !domain) {
      this.cookies = [];
      return;
    }
    const targetDomain = domain?.toLowerCase().replace(/^\./, '');
    this.cookies = this.cookies.filter((c) => {
      const nameMatch = !name || c.name === name;
      const cd = c.domain.toLowerCase().replace(/^\./, '');
      const domainMatch = !targetDomain || cd === targetDomain;
      return !(nameMatch && domainMatch);
    });
  }

  public clear(): void {
    this.cookies = [];
  }

  public ingestSetCookieHeaders(urlStr: string, headers: string[]): void {
    let defaultDomain = '';
    try {
      defaultDomain = new URL(urlStr).hostname.toLowerCase();
    } catch {
      return;
    }
    for (const raw of headers) {
      const parts = raw.split(';').map((s) => s.trim());
      const first = parts[0];
      if (!first) continue;
      const eqIdx = first.indexOf('=');
      if (eqIdx <= 0) continue;
      const name = first.slice(0, eqIdx).trim();
      const value = first.slice(eqIdx + 1).trim();
      let domain = defaultDomain;
      let cookiePath = '/';
      let expires: number | undefined;

      for (const attr of parts.slice(1)) {
        const [kRaw, ...vParts] = attr.split('=');
        const k = (kRaw ?? '').trim().toLowerCase();
        const v = vParts.join('=').trim();
        if (k === 'domain' && v) domain = v.toLowerCase().replace(/^\./, '');
        if (k === 'path' && v) cookiePath = v;
        if (k === 'max-age' && v) {
          const sec = Number(v);
          if (Number.isFinite(sec)) expires = Date.now() + sec * 1000;
        }
        if (k === 'expires' && v) {
          const ts = Date.parse(v);
          if (!Number.isNaN(ts)) expires = ts;
        }
      }

      if (expires && expires <= Date.now()) {
        this.remove(name, domain);
      } else {
        this.set({ name, value, domain, path: cookiePath, expires });
      }
    }
  }

  public headerForUrl(urlStr: string): string {
    this.pruneExpired();
    let parsed: URL;
    try {
      parsed = new URL(urlStr);
    } catch {
      return '';
    }
    const host = parsed.hostname.toLowerCase();
    const pathname = parsed.pathname || '/';
    const matched = this.cookies.filter((c) => {
      const cd = c.domain.toLowerCase().replace(/^\./, '');
      const hostOk = host === cd || host.endsWith('.' + cd);
      const pathOk = pathname.startsWith(c.path || '/');
      return hostOk && pathOk;
    });
    return matched.map((c) => `${c.name}=${c.value}`).join('; ');
  }
}

/** 构造 coda.crypto 宿主能力 */
export function createHostCrypto() {
  const hashFn = (
    algorithm: string,
    data: BytesLike,
    encoding: 'hex' | 'base64' | 'bytes' = 'hex'
  ) => {
    const digest = crypto.createHash(algorithm).update(toBuffer(data)).digest();
    return formatOutput(digest, encoding);
  };

  const runSymmetric = (
    family: 'aes' | 'des' | '3des',
    direction: 'encrypt' | 'decrypt',
    data: BytesLike,
    keyInput: BytesLike,
    options?: {
      mode?: 'ecb' | 'cbc' | 'ctr' | 'gcm';
      iv?: BytesLike;
      padding?: boolean | 'none';
      aad?: BytesLike;
      tag?: BytesLike;
      output?: 'bytes' | 'hex' | 'base64' | 'utf8';
    }
  ) => {
    const key = toBuffer(keyInput);
    const input = toBuffer(data);
    const mode = options?.mode ?? 'cbc';
    const iv = mode === 'ecb' ? null : options?.iv ? toBuffer(options.iv) : Buffer.alloc(family === 'aes' ? 16 : 8);

    let alg: string;
    if (family === 'aes') {
      const bits = key.length * 8;
      if (bits !== 128 && bits !== 192 && bits !== 256) {
        throw new Error(`不支持的 AES 密钥长度: ${bits} bits`);
      }
      alg = `aes-${bits}-${mode}`;
    } else if (family === 'des') {
      alg = `des-${mode}`;
    } else {
      alg = `des-ede3-${mode}`;
    }

    if (direction === 'encrypt') {
      const cipher = crypto.createCipheriv(alg, key, iv);
      if (options?.padding === false || options?.padding === 'none') {
        cipher.setAutoPadding(false);
      }
      if (mode === 'gcm' && options?.aad) {
        (cipher as crypto.CipherGCM).setAAD(toBuffer(options.aad));
      }
      const out = Buffer.concat([cipher.update(input), cipher.final()]);
      if (mode === 'gcm') {
        const tag = (cipher as crypto.CipherGCM).getAuthTag();
        return formatOutput(Buffer.concat([out, tag]), options?.output ?? 'bytes');
      }
      return formatOutput(out, options?.output ?? 'bytes');
    }

    const decipher = crypto.createDecipheriv(alg, key, iv);
    if (options?.padding === false || options?.padding === 'none') {
      decipher.setAutoPadding(false);
    }
    if (mode === 'gcm') {
      if (options?.aad) (decipher as crypto.DecipherGCM).setAAD(toBuffer(options.aad));
      if (options?.tag) (decipher as crypto.DecipherGCM).setAuthTag(toBuffer(options.tag));
    }
    const out = Buffer.concat([decipher.update(input), decipher.final()]);
    return formatOutput(out, options?.output ?? 'bytes');
  };

  /** 大整数模幂（支持裸 RSA 无填充加密，常用于音乐 API 签名） */
  const modPow = (base: bigint, exp: bigint, mod: bigint): bigint => {
    let result = 1n;
    let b = base % mod;
    let e = exp;
    while (e > 0n) {
      if (e & 1n) result = (result * b) % mod;
      e >>= 1n;
      b = (b * b) % mod;
    }
    return result;
  };

  return {
    md5: (data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => hashFn('md5', data, encoding),
    sha1: (data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => hashFn('sha1', data, encoding),
    sha256: (data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => hashFn('sha256', data, encoding),
    sha512: (data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => hashFn('sha512', data, encoding),
    hash: (alg: string, data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => hashFn(alg, data, encoding),
    hmac: (alg: string, key: BytesLike, data: BytesLike, encoding: 'hex' | 'base64' | 'bytes' = 'hex') => {
      const digest = crypto.createHmac(alg, toBuffer(key)).update(toBuffer(data)).digest();
      return formatOutput(digest, encoding);
    },
    aes: {
      encrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('aes', 'encrypt', data, key, options as never),
      decrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('aes', 'decrypt', data, key, options as never),
    },
    des: {
      encrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('des', 'encrypt', data, key, options as never),
      decrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('des', 'decrypt', data, key, options as never),
    },
    tripleDes: {
      encrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('3des', 'encrypt', data, key, options as never),
      decrypt: (data: BytesLike, key: BytesLike, options?: Record<string, unknown>) =>
        runSymmetric('3des', 'decrypt', data, key, options as never),
    },
    rsa: {
      encrypt: (
        data: BytesLike,
        publicKey: string,
        options?: { padding?: 'pkcs1' | 'oaep' | 'oaep-sha256' | 'none'; output?: 'bytes' | 'hex' | 'base64' }
      ) => {
        const input = toBuffer(data);
        const paddingMode = options?.padding ?? 'pkcs1';
        if (paddingMode === 'none' && !publicKey.includes('BEGIN PUBLIC KEY')) {
          // 裸模数 Hex + 公钥指数 65537
          const modHex = publicKey.replace(/\s+/g, '');
          const n = BigInt('0x' + modHex);
          const m = BigInt('0x' + (input.toString('hex') || '00'));
          const c = modPow(m, 65537n, n);
          const hexOut = c.toString(16).padStart(modHex.length, '0');
          return formatOutput(Buffer.from(hexOut, 'hex'), options?.output ?? 'bytes');
        }
        const padding =
          paddingMode === 'none'
            ? crypto.constants.RSA_NO_PADDING
            : paddingMode === 'oaep' || paddingMode === 'oaep-sha256'
              ? crypto.constants.RSA_PKCS1_OAEP_PADDING
              : crypto.constants.RSA_PKCS1_PADDING;
        const encrypted = crypto.publicEncrypt(
          {
            key: publicKey,
            padding,
            oaepHash: paddingMode === 'oaep-sha256' ? 'sha256' : undefined,
          },
          input
        );
        return formatOutput(encrypted, options?.output ?? 'bytes');
      },
    },
    randomBytes: (count: number) => new Uint8Array(crypto.randomBytes(Math.max(0, Math.min(count, 65536)))),
    uuid: () => crypto.randomUUID(),
  };
}

/** 构造 coda.codec 宿主能力 */
export function createHostCodec() {
  return {
    utf8: {
      encode: (text: string) => new Uint8Array(Buffer.from(String(text), 'utf8')),
      decode: (bytes: BytesLike) => toBuffer(bytes).toString('utf8'),
    },
    base64: {
      encode: (bytes: BytesLike, options?: { url?: boolean }) => {
        const b64 = toBuffer(bytes).toString('base64');
        return options?.url ? b64.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : b64;
      },
      decode: (text: string) => {
        const norm = text.replace(/-/g, '+').replace(/_/g, '/');
        return new Uint8Array(Buffer.from(norm, 'base64'));
      },
    },
    hex: {
      encode: (bytes: BytesLike) => toBuffer(bytes).toString('hex'),
      decode: (text: string) => new Uint8Array(Buffer.from(text.replace(/\s+/g, ''), 'hex')),
    },
    latin1: {
      encode: (text: string) => new Uint8Array(Buffer.from(String(text), 'latin1')),
      decode: (bytes: BytesLike) => toBuffer(bytes).toString('latin1'),
    },
    zlib: {
      inflate: (bytes: BytesLike, format: 'zlib' | 'gzip' | 'raw' | 'auto' = 'auto') => {
        const buf = toBuffer(bytes);
        if (format === 'gzip') return new Uint8Array(zlib.gunzipSync(buf));
        if (format === 'raw') return new Uint8Array(zlib.inflateRawSync(buf));
        if (format === 'zlib') return new Uint8Array(zlib.inflateSync(buf));
        try {
          return new Uint8Array(zlib.unzipSync(buf));
        } catch {
          return new Uint8Array(zlib.inflateRawSync(buf));
        }
      },
      deflate: (bytes: BytesLike, format: 'zlib' | 'gzip' | 'raw' = 'zlib') => {
        const buf = toBuffer(bytes);
        if (format === 'gzip') return new Uint8Array(zlib.gzipSync(buf));
        if (format === 'raw') return new Uint8Array(zlib.deflateRawSync(buf));
        return new Uint8Array(zlib.deflateSync(buf));
      },
    },
    gzip: {
      decompress: (bytes: BytesLike) => new Uint8Array(zlib.gunzipSync(toBuffer(bytes))),
      compress: (bytes: BytesLike) => new Uint8Array(zlib.gzipSync(toBuffer(bytes))),
    },
    concat: (...parts: BytesLike[]) => new Uint8Array(Buffer.concat(parts.map(toBuffer))),
  };
}
