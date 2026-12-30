// QuickJS 通用 Web 基础垫片与 Coda (.codaplugin) 宿主 API 注入层。

/// QuickJS 通用基础垫片（编码、Buffer、URL/URLSearchParams、Headers、定时器与宿主 RPC 包装）。
pub const BASE_POLYFILL_JS: &str = r#"
(function () {
  function syncCall(op, payload) {
    var raw = __host_sync(op, JSON.stringify(payload || {}));
    var parsed = JSON.parse(raw);
    if (parsed && parsed.__err) {
      var err = new Error(parsed.message || parsed.__err);
      if (parsed.code) err.code = parsed.code;
      throw err;
    }
    return parsed ? parsed.ok : undefined;
  }

  function asyncCall(op, payload) {
    return __host_async(op, JSON.stringify(payload || {})).then(function (raw) {
      var parsed = JSON.parse(raw);
      if (parsed && parsed.__err) {
        var err = new Error(parsed.message || parsed.__err);
        if (parsed.code) err.code = parsed.code;
        throw err;
      }
      return parsed ? parsed.ok : undefined;
    });
  }

  function bytesToB64(bytes) {
    var u8 = toUint8(bytes);
    var bin = '';
    for (var i = 0; i < u8.length; i++) bin += String.fromCharCode(u8[i]);
    return syncCall('codec_b64_encode', { latin1: bin, url: false });
  }

  function b64ToBytes(b64) {
    var arr = syncCall('codec_b64_decode_arr', { text: String(b64 || '') });
    return new Uint8Array(arr || []);
  }

  function toUint8(input) {
    if (input instanceof Uint8Array) return input;
    if (input instanceof ArrayBuffer) return new Uint8Array(input);
    if (ArrayBuffer.isView(input)) return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
    if (Array.isArray(input)) return new Uint8Array(input);
    if (typeof input === 'string') {
      var arr = syncCall('codec_utf8_encode_arr', { text: input });
      return new Uint8Array(arr || []);
    }
    if (input && typeof input === 'object') {
      if (typeof input.base64 === 'string') return b64ToBytes(input.base64);
      if (typeof input.hex === 'string') {
        var arr2 = syncCall('codec_hex_decode_arr', { text: input.hex });
        return new Uint8Array(arr2 || []);
      }
    }
    return new Uint8Array(0);
  }

  function toHostBytes(input) {
    if (typeof input === 'string') return input;
    if (input && typeof input === 'object' && (typeof input.base64 === 'string' || typeof input.hex === 'string')) {
      return input;
    }
    return { base64: bytesToB64(input) };
  }

  function fromHostOutput(val, encoding) {
    if (!encoding || encoding === 'bytes') {
      if (val && typeof val === 'object' && typeof val.base64 === 'string') return b64ToBytes(val.base64);
      return toUint8(val);
    }
    return val;
  }

  globalThis.__codaRpc = { syncCall: syncCall, asyncCall: asyncCall, bytesToB64: bytesToB64, b64ToBytes: b64ToBytes, toUint8: toUint8, toHostBytes: toHostBytes, fromHostOutput: fromHostOutput };

  globalThis.console = {
    log: function () { syncCall('log', { level: 'info', args: Array.prototype.slice.call(arguments) }); },
    info: function () { syncCall('log', { level: 'info', args: Array.prototype.slice.call(arguments) }); },
    warn: function () { syncCall('log', { level: 'warn', args: Array.prototype.slice.call(arguments) }); },
    error: function () { syncCall('log', { level: 'error', args: Array.prototype.slice.call(arguments) }); },
    debug: function () { syncCall('log', { level: 'debug', args: Array.prototype.slice.call(arguments) }); }
  };

  globalThis.atob = function (s) { return syncCall('codec_atob', { text: String(s) }); };
  globalThis.btoa = function (s) { return syncCall('codec_btoa', { text: String(s) }); };

  globalThis.TextEncoder = function TextEncoder() {};
  globalThis.TextEncoder.prototype.encode = function (s) { return toUint8(String(s || '')); };
  globalThis.TextDecoder = function TextDecoder() {};
  globalThis.TextDecoder.prototype.decode = function (b) {
    return syncCall('codec_utf8_decode', { data: toHostBytes(b) });
  };

  function SimpleHeaders(init) {
    this._map = {};
    if (init instanceof SimpleHeaders) {
      var keys = Object.keys(init._map);
      for (var i = 0; i < keys.length; i++) this._map[keys[i]] = init._map[keys[i]];
    } else if (init && typeof init === 'object') {
      var ks = Object.keys(init);
      for (var j = 0; j < ks.length; j++) this._map[ks[j].toLowerCase()] = String(init[ks[j]]);
    }
  }
  SimpleHeaders.prototype.get = function (k) { var v = this._map[String(k).toLowerCase()]; return v === undefined ? null : v; };
  SimpleHeaders.prototype.set = function (k, v) { this._map[String(k).toLowerCase()] = String(v); };
  SimpleHeaders.prototype.has = function (k) { return Object.prototype.hasOwnProperty.call(this._map, String(k).toLowerCase()); };
  SimpleHeaders.prototype.forEach = function (cb) { var ks = Object.keys(this._map); for (var i = 0; i < ks.length; i++) cb(this._map[ks[i]], ks[i], this); };
  globalThis.Headers = SimpleHeaders;

  function SimpleParams(init) {
    this._entries = [];
    if (typeof init === 'string') {
      var s = init.charAt(0) === '?' ? init.slice(1) : init;
      if (s) {
        var parts = s.split('&');
        for (var i = 0; i < parts.length; i++) {
          var idx = parts[i].indexOf('=');
          var k = idx >= 0 ? decodeURIComponent(parts[i].slice(0, idx).replace(/\+/g, ' ')) : decodeURIComponent(parts[i]);
          var v = idx >= 0 ? decodeURIComponent(parts[i].slice(idx + 1).replace(/\+/g, ' ')) : '';
          this._entries.push([k, v]);
        }
      }
    } else if (init instanceof SimpleParams) {
      this._entries = init._entries.slice();
    } else if (init && typeof init === 'object') {
      var ks = Object.keys(init);
      for (var j = 0; j < ks.length; j++) this._entries.push([ks[j], String(init[ks[j]])]);
    }
  }
  SimpleParams.prototype.set = function (k, v) {
    this._entries = this._entries.filter(function (e) { return e[0] !== String(k); });
    this._entries.push([String(k), String(v)]);
  };
  SimpleParams.prototype.append = function (k, v) { this._entries.push([String(k), String(v)]); };
  SimpleParams.prototype.get = function (k) {
    for (var i = 0; i < this._entries.length; i++) if (this._entries[i][0] === String(k)) return this._entries[i][1];
    return null;
  };
  SimpleParams.prototype.forEach = function (cb) { for (var i = 0; i < this._entries.length; i++) cb(this._entries[i][1], this._entries[i][0], this); };
  SimpleParams.prototype.toString = function () {
    return this._entries.map(function (e) { return encodeURIComponent(e[0]) + '=' + encodeURIComponent(e[1]); }).join('&');
  };
  globalThis.URLSearchParams = SimpleParams;

  function SimpleURL(raw) {
    var parsed = syncCall('parse_url', { url: String(raw) });
    this.protocol = parsed.protocol;
    this.hostname = parsed.hostname;
    this.host = parsed.host;
    this.port = parsed.port;
    this.pathname = parsed.pathname;
    this.search = parsed.search;
    this.hash = parsed.hash;
    this.origin = parsed.origin;
    this.searchParams = new SimpleParams(parsed.search || '');
  }
  SimpleURL.prototype.toString = function () {
    var q = this.searchParams.toString();
    return this.origin + this.pathname + (q ? '?' + q : '') + (this.hash || '');
  };
  globalThis.URL = SimpleURL;

  var timerSeq = 1;
  var cancelledTimers = {};
  globalThis.setTimeout = function (fn, ms) {
    var id = timerSeq++;
    var args = Array.prototype.slice.call(arguments, 2);
    asyncCall('sleep', { ms: Math.max(0, Math.min(Number(ms) || 0, 30000)) }).then(function () {
      if (!cancelledTimers[id] && typeof fn === 'function') fn.apply(null, args);
      delete cancelledTimers[id];
    });
    return id;
  };
  globalThis.clearTimeout = function (id) { cancelledTimers[id] = true; };

  globalThis.Buffer = {
    from: function (input, enc) {
      if (typeof input === 'string') {
        if (enc === 'base64') return b64ToBytes(input);
        if (enc === 'hex') return new Uint8Array(syncCall('codec_hex_decode_arr', { text: input }) || []);
        return toUint8(input);
      }
      return toUint8(input);
    },
    isBuffer: function (v) { return v instanceof Uint8Array; },
    concat: function (list) {
      var total = 0;
      var parts = (list || []).map(toUint8);
      for (var i = 0; i < parts.length; i++) total += parts[i].length;
      var out = new Uint8Array(total);
      var off = 0;
      for (var j = 0; j < parts.length; j++) { out.set(parts[j], off); off += parts[j].length; }
      return out;
    }
  };
})();
"#;

/// Coda (.codaplugin) 宿主 API 注入与统一调用调度垫片。
pub const CODA_SHIM_JS: &str = r#"
(function () {
  var rpc = globalThis.__codaRpc;
  var meta = rpc.syncCall('get_manifest_info', {});
  var sources = {};

  function postCapability(caps) {
    return ['coda.comments@1', 'comments@1'].find(function (key) {
      return caps[key] && typeof caps[key].postComment === 'function';
    }) || '';
  }
  function createCodaHost() {
    return {
      version: '0.2.0',
      plugin: { id: meta.id, version: meta.version },
      sources: {
        register: function (def) {
          var caps = def.capabilities || {};
          sources[def.id] = { id: def.id, capabilities: caps, getAvailability: def.getAvailability };
          rpc.syncCall('register_source', {
            id: def.id,
            capabilities: Object.keys(caps), postCapability: postCapability(caps),
            foreignSongs: !!(caps['playback.audio@1'] && caps['playback.audio@1'].foreignSongs)
          });
          return {
            id: def.id,
            changed: function () {
              rpc.syncCall('register_source', {
                id: def.id,
                capabilities: Object.keys(sources[def.id].capabilities || {}), postCapability: postCapability(caps),
                foreignSongs: !!(sources[def.id].capabilities['playback.audio@1'] && sources[def.id].capabilities['playback.audio@1'].foreignSongs)
              });
            }
          };
        },
        error: function (code, message, details) {
          var e = new Error(message || code);
          e.code = code;
          e.details = details;
          return e;
        }
      },
      net: {
        fetch: function (rawUrl, init) {
          var opts = init || {};
          var headersObj = {};
          if (opts.headers instanceof Headers) {
            opts.headers.forEach(function (v, k) { headersObj[k] = v; });
          } else if (opts.headers && typeof opts.headers === 'object') {
            var ks = Object.keys(opts.headers);
            for (var i = 0; i < ks.length; i++) headersObj[ks[i]] = String(opts.headers[ks[i]]);
          }
          var queryObj = null;
          if (opts.query instanceof URLSearchParams) {
            queryObj = {};
            opts.query.forEach(function (v, k) { queryObj[k] = v; });
          } else if (opts.query && typeof opts.query === 'object') {
            queryObj = opts.query;
          }
          var payload = {
            url: typeof rawUrl === 'string' ? rawUrl : rawUrl.toString(),
            method: opts.method || 'GET',
            headers: headersObj,
            userAgent: opts.userAgent || null,
            query: queryObj,
            cookies: opts.cookies !== false,
            redirect: opts.redirect || 'follow',
            insecureLocalTls: !!opts.insecureLocalTls,
            timeout: opts.timeout || 20000
          };
          if (opts.json !== undefined) {
            payload.json = opts.json;
          } else if (opts.form !== undefined) {
            payload.form = opts.form instanceof URLSearchParams ? opts.form.toString() : opts.form;
          } else if (opts.body !== undefined && opts.body !== null) {
            payload.bodyBase64 = rpc.bytesToB64(opts.body);
          }
          return __host_fetch(JSON.stringify(payload)).then(function (res) {
            var hdrs = new Headers(res.headers || {});
            var rawBytesCache = null;
            var textCache = null;
            function ensureBytes() {
              if (rawBytesCache === null) rawBytesCache = res.readBytes();
              return rawBytesCache;
            }
            function ensureText() {
              if (textCache === null) textCache = res.readText();
              return textCache;
            }
            return {
              status: res.status,
              statusText: res.statusText || '',
              ok: res.status >= 200 && res.status < 300,
              url: res.url,
              redirected: !!res.redirected,
              headers: hdrs,
              setCookies: Array.isArray(res.setCookies) ? res.setCookies : [],
              bytes: function () { return Promise.resolve(ensureBytes()); },
              arrayBuffer: function () { var b = ensureBytes(); return Promise.resolve(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength)); },
              text: function () { return Promise.resolve(ensureText()); },
              json: function () { return Promise.resolve(JSON.parse(ensureText() || 'null')); }
            };
          });
        },
        cookies: {
          list: function (domain) { return rpc.syncCall('cookie_list', { domain: domain || null }); },
          get: function (name, domain) { return rpc.syncCall('cookie_get', { name: name, domain: domain || null }); },
          set: function (cookie) { rpc.syncCall('cookie_set', { cookie: cookie }); },
          remove: function (name, domain) { rpc.syncCall('cookie_remove', { name: name || null, domain: domain || null }); },
          clear: function () { rpc.syncCall('cookie_clear', {}); }
        },
        multipart: function (fields) {
          var mapped = (fields || []).map(function (f) {
            return { name: f.name, value: rpc.toHostBytes(f.value), filename: f.filename || null, contentType: f.contentType || null };
          });
          var res = rpc.syncCall('net_multipart', { fields: mapped });
          return rpc.b64ToBytes(res.base64 || '');
        }
      },
      crypto: {
        md5: function (d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hash', { alg: 'md5', data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        sha1: function (d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hash', { alg: 'sha1', data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        sha256: function (d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hash', { alg: 'sha256', data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        sha512: function (d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hash', { alg: 'sha512', data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        hash: function (alg, d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hash', { alg: alg, data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        hmac: function (alg, k, d, enc) { return rpc.fromHostOutput(rpc.syncCall('crypto_hmac', { alg: alg, key: rpc.toHostBytes(k), data: rpc.toHostBytes(d), output: enc || 'hex' }), enc || 'hex'); },
        aes: {
          encrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: 'aes', encrypt: true, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, aad: opts.aad ? rpc.toHostBytes(opts.aad) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); },
          decrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: 'aes', encrypt: false, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, aad: opts.aad ? rpc.toHostBytes(opts.aad) : null, tag: opts.tag ? rpc.toHostBytes(opts.tag) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); }
        },
        des: {
          encrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: 'des', encrypt: true, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); },
          decrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: 'des', encrypt: false, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); }
        },
        tripleDes: {
          encrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: '3des', encrypt: true, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); },
          decrypt: function (d, k, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_sym', { family: '3des', encrypt: false, data: rpc.toHostBytes(d), key: rpc.toHostBytes(k), mode: opts.mode || 'cbc', iv: opts.iv ? rpc.toHostBytes(opts.iv) : null, padding: opts.padding !== false && opts.padding !== 'none', output: opts.output || 'bytes' }), opts.output || 'bytes'); }
        },
        rsa: {
          encrypt: function (d, pub, o) { var opts = o || {}; return rpc.fromHostOutput(rpc.syncCall('crypto_rsa', { data: rpc.toHostBytes(d), publicKey: String(pub), padding: opts.padding || 'pkcs1', output: opts.output || 'bytes' }), opts.output || 'bytes'); }
        },
        modPow: function (baseHex, expHex, modHex, width) {
          return rpc.syncCall('qplug_modpow', { baseHex: String(baseHex), exponentHex: String(expHex), modulusHex: String(modHex), width: width || null });
        },
        x25519: function (scalar, point, o) {
          var opts = o || {};
          var enc = opts.output || 'bytes';
          var out = rpc.syncCall('qplug_x25519', { scalar: rpc.toHostBytes(scalar), point: point ? rpc.toHostBytes(point) : null, outputEncoding: enc });
          return rpc.fromHostOutput(out, enc);
        },
        randomBytes: function (n) { return rpc.b64ToBytes(rpc.syncCall('crypto_random', { len: n || 16 }).base64); },
        uuid: function () { return rpc.syncCall('crypto_uuid', {}); }
      },
      media: {
        publishSegmentedStream: function (d, m) { return rpc.asyncCall('media_stream_publish', { descriptor: d, moduleId: m }); },
        createAudioBlob: function (o) { var opts = o || {}; return rpc.syncCall('media_blob_create', { mimeType: opts.mimeType || null, ext: opts.ext || null }); },
        appendAudioChunk: function (handle, chunk) { return rpc.syncCall('media_blob_append', { handle: String(handle), data: rpc.toHostBytes(chunk) }); },
        finishAudioBlob: function (handle) { return rpc.syncCall('media_blob_finish', { handle: String(handle) }); },
        discardAudioBlob: function (handle) { return rpc.syncCall('media_blob_discard', { handle: String(handle) }); },
        publishLocalFile: function (rel, o) { var opts = o || {}; return rpc.syncCall('media_blob_publish_local', { relativePath: String(rel || ''), mimeType: opts.mimeType || null, ttlMs: opts.ttlMs || null }); },
        publishAudio: function (bytes, o) {
          var opts = o || {};
          var u8 = rpc.toUint8(bytes);
          var handle = rpc.syncCall('media_blob_create', { mimeType: opts.mimeType || null, ext: opts.ext || null });
          try {
            var step = 512 * 1024;
            for (var off = 0; off < u8.length; off += step) {
              var slice = u8.subarray(off, Math.min(off + step, u8.length));
              rpc.syncCall('media_blob_append', { handle: handle, data: { base64: rpc.bytesToB64(slice) } });
            }
            return rpc.syncCall('media_blob_finish', { handle: handle });
          } catch (e) {
            try { rpc.syncCall('media_blob_discard', { handle: handle }); } catch (_) {}
            throw e;
          }
        }
      },
      native: {
        isAvailable: function (m) { return rpc.asyncCall('native_is_available', { moduleId: m || null }); },
        info: function () { return rpc.asyncCall('native_info', {}); },
        call: function (m, op, params, o) { var opts = o || {}; return rpc.asyncCall('native_call', { moduleId: String(m || ''), method: String(op || ''), params: params === undefined ? {} : params, timeoutMs: opts.timeoutMs || null }); },
        invoke: function (method, params, o) {
          var opts = o || {};
          return rpc.asyncCall('native_invoke', {
            method: String(method || ''),
            params: params === undefined ? {} : params,
            inputBlobUrl: opts.inputBlobUrl || null,
            timeoutMs: opts.timeoutMs || null
          });
        },
        invokeToBlob: function (method, params, o) {
          var opts = o || {};
          return rpc.asyncCall('native_invoke_blob', {
            method: String(method || ''),
            params: params === undefined ? {} : params,
            mimeType: opts.mimeType || null,
            ext: opts.ext || null,
            inputBlobUrl: opts.inputBlobUrl || null,
            timeoutMs: opts.timeoutMs || null
          });
        }
      },
      codec: {
        utf8: {
          encode: function (t) { return rpc.toUint8(String(t)); },
          decode: function (b) { return rpc.syncCall('codec_utf8_decode', { data: rpc.toHostBytes(b) }); }
        },
        base64: {
          encode: function (b, o) { return rpc.syncCall('codec_b64_bytes', { data: rpc.toHostBytes(b), url: !!(o && o.url) }); },
          decode: function (t) { return rpc.b64ToBytes(String(t)); }
        },
        hex: {
          encode: function (b) { return rpc.syncCall('codec_hex_encode', { data: rpc.toHostBytes(b) }); },
          decode: function (t) { return new Uint8Array(rpc.syncCall('codec_hex_decode_arr', { text: String(t) }) || []); }
        },
        latin1: {
          encode: function (t) { return new Uint8Array(Array.prototype.map.call(String(t), function (c) { return c.charCodeAt(0) & 255; })); },
          decode: function (b) { var u = rpc.toUint8(b), s = ''; for (var i = 0; i < u.length; i++) s += String.fromCharCode(u[i]); return s; }
        },
        zlib: {
          inflate: function (b, fmt) { return rpc.b64ToBytes(rpc.syncCall('codec_inflate', { data: rpc.toHostBytes(b), format: fmt || 'auto' }).base64); },
          deflate: function (b, fmt) { return rpc.b64ToBytes(rpc.syncCall('codec_deflate', { data: rpc.toHostBytes(b), format: fmt || 'zlib' }).base64); }
        },
        gzip: {
          decompress: function (b) { return rpc.b64ToBytes(rpc.syncCall('codec_inflate', { data: rpc.toHostBytes(b), format: 'gzip' }).base64); },
          compress: function (b) { return rpc.b64ToBytes(rpc.syncCall('codec_deflate', { data: rpc.toHostBytes(b), format: 'gzip' }).base64); }
        },
        concat: function () { return Buffer.concat(Array.prototype.slice.call(arguments)); }
      },
      decrypt: {
        schemes: function () { return { audio: [], lyrics: [] }; },
        lyrics: function () { throw new Error('当前轻量音源桥接宿主暂未启用专有加密歌词解码'); },
        lrcxTiming: function () { return function () { return null; }; }
      },
      storage: {
        get: function (k, fb) { var r = rpc.syncCall('storage_get', { key: k }); return r.found ? r.value : fb; },
        set: function (k, v) { rpc.syncCall('storage_set', { key: k, value: v }); },
        remove: function (k) { rpc.syncCall('storage_remove', { key: k }); },
        keys: function () { return rpc.syncCall('storage_keys', {}); }
      },
      secrets: {
        get: function (s) { return rpc.syncCall('secret_get', { slot: s }); },
        set: function (s, v) { rpc.syncCall('secret_set', { slot: s, value: v }); },
        remove: function (s) { rpc.syncCall('secret_remove', { slot: s }); },
        legacy: function () { return null; }
      },
      ui: {
        openWebSession: function () { return Promise.reject(new Error('纯音源模式未开启交互式网页登录')); },
        openPage: function () { return Promise.reject(new Error('纯音源模式未开启后台网页')); },
        openExternal: function () { return Promise.resolve(); },
        toast: function (t) { rpc.syncCall('log', { level: 'info', args: ['[Toast] ' + String(t)] }); }
      },
      device: { platform: meta.platform, osVersion: 'Coda-Omni-Rust/0.1.21', appVersion: '0.2.0', language: 'zh-Hans', deviceId: meta.deviceId },
      i18n: {
        language: function () { return 'zh-Hans'; },
        text: function (key, values) {
          var tpl = (meta.locales && meta.locales[key]) || key;
          if (values) {
            var ks = Object.keys(values);
            for (var i = 0; i < ks.length; i++) tpl = tpl.split('{' + ks[i] + '}').join(String(values[ks[i]]));
          }
          return tpl;
        }
      },
      log: {
        debug: function () { rpc.syncCall('log', { level: 'debug', args: Array.prototype.slice.call(arguments) }); },
        info: function () { rpc.syncCall('log', { level: 'info', args: Array.prototype.slice.call(arguments) }); },
        warn: function () { rpc.syncCall('log', { level: 'warn', args: Array.prototype.slice.call(arguments) }); },
        error: function () { rpc.syncCall('log', { level: 'error', args: Array.prototype.slice.call(arguments) }); }
      }
    };
  }

  globalThis.__codaBoot = async function (code) {
    var mod = { exports: {} };
    var fn = new Function('module', 'exports', code);
    fn(mod, mod.exports);
    var act = (mod.exports && mod.exports.activate) || (typeof mod.exports === 'function' ? mod.exports : null);
    if (typeof act !== 'function') throw new Error('插件入口未导出 activate(coda) 函数');
    await Promise.resolve(act(createCodaHost()));
    return JSON.stringify({ ok: true });
  };

  globalThis.__codaInvoke = async function (sourceId, capability, method, argsJson) {
    var src = sources[sourceId];
    if (!src) throw new Error('音源不存在: ' + sourceId);
    var cap = src.capabilities[capability];
    if (!cap) throw new Error('音源不支持能力: ' + capability);
    var args = JSON.parse(argsJson || '[]');
    // 旧插件只有完整资料库接口时，也只将歌单元数据带出沙盒。上游错误直接传递。
    if (capability === 'library@1' && method === '__playlistSummary') {
      var page = typeof cap.getUserPlaylists === 'function' ? await cap.getUserPlaylists() : null;
      if (page == null && typeof cap.getUserLibrary === 'function') {
        var library = await cap.getUserLibrary();
        page = library && library.playlists;
      }
      var list = Array.isArray(page) ? page : page && (page.playlists || page.items);
      if (!Array.isArray(list)) throw new Error('歌单摘要格式错误');
      return JSON.stringify({ ok: list.map(function (item) {
        if (!item || typeof item !== 'object') throw new Error('歌单信息格式错误');
        var { tracks, songs, items, ...metadata } = item;
        return metadata;
      }) });
    }
    // 内置单沙盒真并发聚合搜索（一次 Promise.all 并发拉取单曲/歌手/专辑，彻底消除 Actor 串行排队瓶颈）
    if (capability === 'search@1' && method === '__bundle') {
      var kw = String(args[0] || '');
      var songLim = Number(args[1] || 25) || 25;
      var artistLim = Number(args[2] || 14) || 14;
      var albumLim = Number(args[3] || 15) || 15;
      var offset = Number(args[4] || 0) || 0;
      var safeRun = function (fn, lim) {
        if (typeof fn !== 'function') return Promise.resolve({ items: [] });
        return Promise.resolve().then(function () { return fn.call(cap, kw, lim, offset); }).catch(function () { return { items: [] }; });
      };
      var trio = await Promise.all([
        safeRun(cap.searchSongs, songLim),
        safeRun(cap.searchArtists, artistLim),
        safeRun(cap.searchAlbums, albumLim)
      ]);
      return JSON.stringify({ ok: { songs: trio[0] || { items: [] }, artists: trio[1] || { items: [] }, albums: trio[2] || { items: [] } } });
    }
    var fn = cap[method];
    if (typeof fn !== 'function') throw new Error('能力未实现方法: ' + capability + '.' + method);
    var result = await Promise.resolve(fn.apply(cap, args));
    return JSON.stringify({ ok: result === undefined ? null : result });
  };

  globalThis.__codaInspectAuth = async function (sourceId) {
    var src = sources[sourceId];
    if (!src || !src.capabilities || !src.capabilities['auth@1']) {
      return JSON.stringify({ ok: { supported: false } });
    }
    var auth = src.capabilities['auth@1'];
    var authorizeUrl = typeof auth.webLoginAuthorizeUrl === 'string' ? auth.webLoginAuthorizeUrl.trim() : '';
    var tf = auth.twoFactorChallenge && typeof auth.twoFactorChallenge === 'object' ? auth.twoFactorChallenge : null;
    var twoStepBeginMethod = typeof auth.beginTwoStepLogin === 'function' ? 'beginTwoStepLogin'
      : (typeof auth.storeLoginBegin === 'function' ? 'storeLoginBegin' : null);
    var twoStepVerifyMethod = (tf && typeof tf.verifyMethod === 'string' && typeof auth[tf.verifyMethod] === 'function') ? tf.verifyMethod
      : (typeof auth.verifyTwoStepLogin === 'function' ? 'verifyTwoStepLogin'
        : (typeof auth.storeLoginVerify === 'function' ? 'storeLoginVerify' : null));
    var twoStepSendMethod = (tf && typeof tf.sendMethod === 'string' && typeof auth[tf.sendMethod] === 'function') ? tf.sendMethod
      : (typeof auth.sendTwoFactorCode === 'function' ? 'sendTwoFactorCode'
        : (typeof auth.storeLoginSendCode === 'function' ? 'storeLoginSendCode' : null));
    var hasTwoStep = !!(twoStepBeginMethod && twoStepVerifyMethod);
    var hasPasswordLogin = typeof auth.passwordLogin === 'function';
    var hasSms = typeof auth.sendSmsCode === 'function' && typeof auth.smsLogin === 'function';
    var pwdFields = Array.isArray(auth.passwordFields) ? auth.passwordFields
      : (auth.storeLogin && Array.isArray(auth.storeLogin.fields) ? auth.storeLogin.fields : []);
    var rawKind = typeof auth.passwordAccountKind === 'string' ? auth.passwordAccountKind
      : (typeof auth.accountKind === 'string' ? auth.accountKind : '');
    rawKind = rawKind.trim().toLowerCase();
    var hasEmailField = pwdFields.some(function (f) { return f && (f.type === 'email' || f.name === 'email'); });
    var hasPhoneField = pwdFields.some(function (f) { return f && (f.type === 'tel' || f.name === 'phone' || f.name === 'countryCode'); });
    var passwordAccountKind = (rawKind === 'email' || rawKind === 'phone' || rawKind === 'account') ? rawKind
      : (hasEmailField && !hasPhoneField ? 'email'
        : (hasPhoneField ? 'phone'
          : (hasTwoStep && !hasSms ? 'email' : (hasSms ? 'phone' : 'account'))));
    var requiresCountryCode = typeof auth.requiresCountryCode === 'boolean' ? auth.requiresCountryCode
      : (typeof auth.passwordRequiresCountryCode === 'boolean' ? auth.passwordRequiresCountryCode : passwordAccountKind === 'phone');
    var passwordRequiresNativeAddon = typeof auth.passwordRequiresNativeAddon === 'boolean' ? auth.passwordRequiresNativeAddon
      : (typeof auth.requiresNativeAddon === 'boolean' ? auth.requiresNativeAddon
        : !!(auth.storeLogin || hasTwoStep || (typeof auth.loginUi === 'string' && auth.loginUi.toLowerCase().indexOf('native') >= 0)));
    return JSON.stringify({
      ok: {
        supported: true,
        qr: typeof auth.createQr === 'function' && typeof auth.checkLogin === 'function',
        sms: hasSms,
        password: hasPasswordLogin || hasTwoStep,
        hasPasswordLogin: hasPasswordLogin,
        twoStep: hasTwoStep,
        twoStepBeginMethod: twoStepBeginMethod,
        twoStepVerifyMethod: twoStepVerifyMethod,
        twoStepSendMethod: twoStepSendMethod,
        passwordAccountKind: passwordAccountKind,
        requiresCountryCode: requiresCountryCode,
        passwordRequiresNativeAddon: passwordRequiresNativeAddon,
        localQuick: typeof auth.detectLocalAccounts === 'function' && typeof auth.localQuickLogin === 'function',
        cookie: typeof auth.restoreSession === 'function' || typeof auth.credentialLogin === 'function',
        webLogin: !!(authorizeUrl || auth.webLoginUrl),
        webLoginAuthorizeUrl: authorizeUrl || null,
        webLoginUrl: auth.webLoginUrl || null,
        webLoginTitle: auth.webLoginTitle || null,
        webLoginHint: auth.webLoginHint || null,
        webLoginExtractScript: auth.webLoginExtractScript || null,
        webLoginTokenLabel: auth.webLoginTokenLabel || null,
        loginButtonLabel: auth.loginButtonLabel || null,
        qrChannels: Array.isArray(auth.qrChannels) ? auth.qrChannels : [],
        hasProfile: typeof auth.getProfile === 'function', hasMembership: typeof auth.getMembership === 'function',
        hasValidate: typeof auth.validate === 'function', hasRestoreSession: typeof auth.restoreSession === 'function',
        hasLogout: typeof auth.logout === 'function', hasRevoke: typeof auth.revoke === 'function',
        hasLibrary: !!(src.capabilities['library@1']),
        supportsSetLiked: typeof (src.capabilities['library@1'] || {}).setLiked === 'function'
      }
    });
  };
})();
"#;
