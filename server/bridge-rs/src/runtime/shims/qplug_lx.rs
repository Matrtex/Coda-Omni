// QPlayer (.qplug ABI v1.0) 与洛雪自定义音源脚本 (globalThis.lx) 沙盒适配垫片。

/// QPlayer (.qplug ABI v1.0) 宿主 API 与自动能力桥接垫片（将 handlers 自动映射为 Coda 统一能力）。
pub const QPLUG_SHIM_JS: &str = r#"
(function () {
  var rpc = globalThis.__codaRpc;
  var meta = rpc.syncCall('get_manifest_info', {});
  var moduleCache = {};
  var registeredHandlers = {};

  function resolveModulePath(fromPath, request) {
    var baseParts = String(fromPath || '').split('/');
    baseParts.pop();
    var reqParts = String(request || '').replace(/\\/g, '/').split('/');
    for (var i = 0; i < reqParts.length; i++) {
      var p = reqParts[i];
      if (!p || p === '.') continue;
      if (p === '..') { if (baseParts.length > 0) baseParts.pop(); }
      else baseParts.push(p);
    }
    var joined = baseParts.join('/');
    if (!joined.endsWith('.js')) joined += '.js';
    return joined;
  }

  function loadModule(relPath) {
    if (moduleCache[relPath]) return moduleCache[relPath].exports;
    var src = rpc.syncCall('read_module', { path: relPath });
    var mod = { exports: {} };
    moduleCache[relPath] = mod;
    var localRequire = function (req) { return loadModule(resolveModulePath(relPath, req)); };
    var fn = new Function('module', 'exports', 'require', 'qplayer', src.code);
    fn(mod, mod.exports, localRequire, globalThis.qplayer);
    return mod.exports;
  }

  globalThis.qplayer = {
    pluginId: meta.id,
    register: function (obj) {
      if (obj && obj.handlers) registeredHandlers = obj.handlers;
    },
    call: function (method, args) {
      var a = args || {};
      if (method === 'http.request') return rpc.asyncCall('qplug_http', a);
      if (method === 'storage.get') {
        var r = rpc.syncCall('storage_get', { key: a.key });
        return Promise.resolve(r.found ? r.value : null);
      }
      if (method === 'storage.put') {
        rpc.syncCall('storage_set', { key: a.key, value: a.value });
        return Promise.resolve(true);
      }
      if (method === 'storage.delete') {
        return Promise.resolve(!!rpc.syncCall('storage_remove', { key: a.key }));
      }
      if (method === 'credentials.get') return Promise.resolve(rpc.syncCall('secret_get', { slot: a.key }));
      if (method === 'credentials.put') {
        rpc.syncCall('secret_set', { slot: a.key, value: String(a.value || '') });
        return Promise.resolve(true);
      }
      if (method === 'credentials.delete') {
        rpc.syncCall('secret_remove', { slot: a.key });
        return Promise.resolve(true);
      }
      if (method === 'crypto.sha256') {
        return Promise.resolve(rpc.syncCall('crypto_hash', { alg: 'sha256', data: String(a.value || ''), output: 'hex' }));
      }
      if (method === 'crypto.digest') return Promise.resolve(rpc.syncCall('qplug_digest', a));
      if (method === 'crypto.random') return Promise.resolve(rpc.syncCall('qplug_random', a));
      if (method === 'crypto.aes') return Promise.resolve(rpc.syncCall('qplug_aes', a));
      if (method === 'crypto.hmac') return Promise.resolve(rpc.syncCall('qplug_hmac', a));
      if (method === 'crypto.modPow') return Promise.resolve(rpc.syncCall('qplug_modpow', a));
      if (method === 'crypto.x25519') return Promise.resolve(rpc.syncCall('qplug_x25519', a));
      if (method === 'compression.gunzip') return Promise.resolve(rpc.syncCall('qplug_gunzip', a));
      if (method === 'notifications.toast') {
        rpc.syncCall('log', { level: 'info', args: ['[Toast] ' + String(a.message || '')] });
        return Promise.resolve(true);
      }
      return Promise.reject(new Error('纯音源模式未实现宿主调用: ' + method));
    }
  };

  function mapSong(s) {
    if (!s) return null;
    return {
      id: String(s.id || ''),
      sourceId: meta.id,
      title: s.title || s.name || '未命名曲目',
      artists: Array.isArray(s.artists) ? s.artists : [],
      album: s.album || undefined,
      durationMs: Number(s.durationMs) || 0,
      coverUrl: s.artworkUrl || s.artworkThumbUrl || s.coverUrl || undefined,
      playable: s.playable !== false
    };
  }

  function mapPlaylist(p) {
    if (!p) return null;
    return {
      id: String(p.id || ''),
      sourceId: meta.id,
      title: p.name || p.title || '未命名歌单',
      name: p.name || p.title || '未命名歌单',
      description: p.description || '',
      coverUrl: p.artworkUrl || p.artworkThumbUrl || p.coverUrl || undefined,
      trackCount: Number(p.trackCount) || (Array.isArray(p.songs) ? p.songs.length : 0),
      songs: Array.isArray(p.songs) ? p.songs.map(mapSong).filter(Boolean) : undefined
    };
  }

  function mapAlbum(al) {
    if (!al) return null;
    return {
      id: String(al.id || ''),
      sourceId: meta.id,
      title: al.name || al.title || '未命名专辑',
      name: al.name || al.title || '未命名专辑',
      description: al.description || '',
      coverUrl: al.artworkUrl || al.artworkThumbUrl || al.coverUrl || undefined,
      artists: Array.isArray(al.artists) ? al.artists : [],
      songs: Array.isArray(al.songs) ? al.songs.map(mapSong).filter(Boolean) : undefined
    };
  }

  function mapArtist(ar) {
    if (!ar) return null;
    return {
      id: String(ar.id || ''),
      sourceId: meta.id,
      name: ar.name || '未知歌手',
      description: ar.description || '',
      coverUrl: ar.artworkUrl || ar.artworkThumbUrl || ar.coverUrl || undefined,
      songs: Array.isArray(ar.songs) ? ar.songs.map(mapSong).filter(Boolean) : undefined,
      albums: Array.isArray(ar.albums) ? ar.albums.map(mapAlbum).filter(Boolean) : undefined
    };
  }

  function buildUnifiedCaps(h) {
    var caps = {};
    if (h.searchSongs || h.searchAlbums || h.searchArtists || h.searchPlaylists) {
      caps['search@1'] = {
        searchSongs: async function (kw, limit) {
          if (!h.searchSongs) return { items: [], hasMore: false };
          var res = await Promise.resolve(h.searchSongs({ query: kw, cursor: '', limit: limit || 20 }));
          return { items: (res && res.items || []).map(mapSong).filter(Boolean), hasMore: !!(res && res.nextCursor) };
        },
        searchAlbums: async function (kw, limit) {
          if (!h.searchAlbums) return { items: [], hasMore: false };
          var res = await Promise.resolve(h.searchAlbums({ query: kw, cursor: '', limit: limit || 20 }));
          return { items: (res && res.items || []).map(mapAlbum).filter(Boolean), hasMore: !!(res && res.nextCursor) };
        },
        searchArtists: async function (kw, limit) {
          if (!h.searchArtists) return { items: [], hasMore: false };
          var res = await Promise.resolve(h.searchArtists({ query: kw, cursor: '', limit: limit || 20 }));
          return { items: (res && res.items || []).map(mapArtist).filter(Boolean), hasMore: !!(res && res.nextCursor) };
        },
        searchPlaylists: async function (kw, limit) {
          if (!h.searchPlaylists) return { items: [], hasMore: false };
          var res = await Promise.resolve(h.searchPlaylists({ query: kw, cursor: '', limit: limit || 20 }));
          return { items: (res && res.items || []).map(mapPlaylist).filter(Boolean), hasMore: !!(res && res.nextCursor) };
        }
      };
    }
    if (h.home) {
      caps['recommendations@1'] = {
        getRecommendations: async function () {
          var res = await Promise.resolve(h.home({ limit: 20 }));
          var playlists = (res && res.playlists || []).map(mapPlaylist).filter(Boolean);
          if (res && Array.isArray(res.sections)) {
            for (var i = 0; i < res.sections.length; i++) {
              var sec = res.sections[i];
              if (sec && Array.isArray(sec.playlists)) {
                playlists = playlists.concat(sec.playlists.map(mapPlaylist).filter(Boolean));
              }
            }
          }
          return { songs: (res && res.songs || []).map(mapSong).filter(Boolean), playlists: playlists };
        },
        getRecommendedSongs: async function () {
          var res = await Promise.resolve(h.home({ limit: 20 }));
          return (res && res.songs || []).map(mapSong).filter(Boolean);
        },
        getRecommendedPlaylists: async function () {
          var res = await Promise.resolve(h.home({ limit: 20 }));
          return (res && res.playlists || []).map(mapPlaylist).filter(Boolean);
        }
      };
    }
    if (h.resolveStream) {
      caps['playback.audio@1'] = {
        getAudioSource: async function (song, quality) {
          var res = await Promise.resolve(h.resolveStream({ id: String(song.id || ''), quality: quality || 'lossless' }));
          if (!res || !res.url) return null;
          return { url: res.url, headers: res.headers || undefined, mimeType: res.mimeType || undefined, quality: quality || 'lossless' };
        }
      };
    }
    if (h.lyrics) {
      caps['lyrics@1'] = {
        getLyrics: async function (song) {
          var res = await Promise.resolve(h.lyrics({ id: String(song.id || '') }));
          var assets = (res && res.assets) || [];
          var orig = null, trans = null, roma = null;
          for (var i = 0; i < assets.length; i++) {
            var a = assets[i];
            if (!a || !a.text) continue;
            var role = a.role || 'original';
            if (role === 'original' && !orig) orig = a;
            else if (role === 'translation' && !trans) trans = a;
            else if (role === 'romanization' && !roma) roma = a;
          }
          return {
            main: orig ? { format: orig.format || 'lrc', text: orig.text } : undefined,
            lrc: orig ? orig.text : undefined,
            translation: trans ? trans.text : undefined,
            romanization: roma ? roma.text : undefined
          };
        }
      };
    }
    if (h.songComments) {
      caps['coda.comments@1'] = {
        getComments: async function (song, sort, _offset, limit) {
          var res = await Promise.resolve(h.songComments({ id: String(song.id || ''), sort: sort || 'hot', cursor: '', limit: limit || 20 }));
          var mapped = ((res && res.items) || []).map(function (c, idx) {
            return {
              id: String(c.id || idx),
              content: c.content || '',
              likedCount: Number(c.likeCount) || 0,
              time: c.timeMs || undefined,
              user: { nickname: c.author || '听友', avatarUrl: c.avatarUrl || undefined }
            };
          });
          return { items: mapped, comments: mapped, total: res && res.totalCount, hasMore: !!(res && res.nextCursor) };
        }
      };
    }
    if (h.playlistDetails || h.albumDetails || h.artistDetails) {
      caps['catalog@1'] = {
        getPlaylistDetail: async function (p) {
          if (!h.playlistDetails) return null;
          var pid = typeof p === 'string' ? p : String((p && p.id) || '');
          return mapPlaylist(await Promise.resolve(h.playlistDetails({ id: pid })));
        },
        getAlbumDetail: async function (al) {
          if (!h.albumDetails) return null;
          var aid = typeof al === 'string' ? al : String((al && al.id) || '');
          return mapAlbum(await Promise.resolve(h.albumDetails({ id: aid })));
        },
        getArtistDetail: async function (ar) {
          if (!h.artistDetails) return null;
          var rid = typeof ar === 'string' ? ar : String((ar && ar.id) || '');
          return mapArtist(await Promise.resolve(h.artistDetails({ id: rid })));
        }
      };
    }
    if (h.login || h.account) {
      caps['auth@1'] = {
        _qplugMethods: async function () {
          if (!h.login) return [];
          var ms = await Promise.resolve(h.login({ operation: 'methods', platform: 'desktop' }));
          return Array.isArray(ms) ? ms : [];
        },
        createQr: async function (channel) {
          if (!h.login) throw new Error('插件未实现登录能力');
          var methodId = channel;
          if (!methodId) {
            var ms = await caps['auth@1']._qplugMethods();
            var qrMethod = ms.find(function (m) { return String(m.type || '').toLowerCase() === 'qr'; });
            methodId = qrMethod ? qrMethod.id : 'qr';
          }
          var ch = await Promise.resolve(h.login({ operation: 'begin', methodId: methodId }));
          return {
            key: String((ch && ch.id) || methodId || 'qr'),
            url: (ch && ch.qrContent) || undefined,
            imageBase64: (ch && ch.qrImageBase64) || undefined,
            prompt: (ch && ch.message) || undefined
          };
        },
        checkLogin: async function (key) {
          if (!h.login) throw new Error('插件未实现登录能力');
          var ch = await Promise.resolve(h.login({ operation: 'poll', challengeId: key }));
          var rawStatus = String((ch && ch.status) || 'waiting').toLowerCase();
          var mappedStatus = rawStatus === 'success' ? 'confirmed' : (rawStatus === 'failed' ? 'error' : rawStatus);
          var acc = ch && ch.account;
          return {
            status: mappedStatus,
            credentials: mappedStatus === 'confirmed' ? { qplugSession: 'active' } : undefined,
            nickname: acc ? (acc.displayName || '') : undefined,
            message: (ch && ch.message) || undefined
          };
        },
        credentialLogin: async function (credential, methodId) {
          if (!h.login) throw new Error('插件未实现凭据登录');
          var mid = methodId;
          if (!mid) {
            var ms = await caps['auth@1']._qplugMethods();
            var cm = ms.find(function (m) {
              var t = String(m.type || '').toLowerCase();
              return t === 'credential' || t === 'web';
            });
            mid = cm ? cm.id : 'credential';
          }
          var ch = await Promise.resolve(h.login({ operation: 'submit', methodId: mid, credential: String(credential || '') }));
          var rawStatus = String((ch && ch.status) || '').toLowerCase();
          if (rawStatus !== 'success' && rawStatus !== 'confirmed') {
            throw new Error((ch && ch.message) || '凭据校验失败');
          }
          var acc = ch && ch.account;
          return {
            credentials: { qplugCredential: String(credential || '') },
            nickname: acc ? (acc.displayName || '') : undefined
          };
        },
        restoreSession: async function (creds) {
          var raw = (creds && (creds.qplugCredential || creds.cookie)) || '';
          if (raw) {
            if (h.login) await caps['auth@1'].credentialLogin(raw);
            return true;
          }
          if (creds && creds.qplugSession === 'active' && h.account) {
            var acc = await Promise.resolve(h.account({}));
            if (acc && acc.loggedIn) return true;
          }
          throw new Error('缺少有效凭据');
        },
        getProfile: async function () {
          if (!h.account) return null;
          var acc = await Promise.resolve(h.account({}));
          if (!acc || !acc.loggedIn) return null;
          return {
            userId: String(acc.id || ''),
            nickname: acc.displayName || '',
            avatarUrl: acc.avatarUrl || undefined,
            vipType: Number(acc.membershipTier) || 0
          };
        },
        logout: async function () {
          if (h.login) await Promise.resolve(h.login({ operation: 'logout' }));
        }
      };
    }
    if (h.userPlaylists || h.like || h.savedAlbums) {
      caps['library@1'] = {
        getUserPlaylists: async function () {
          if (!h.userPlaylists) return [];
          var list = await Promise.resolve(h.userPlaylists({ limit: 100 }));
          return (Array.isArray(list) ? list : []).map(mapPlaylist).filter(Boolean);
        },
        getLikedSongs: async function () {
          if (!h.like) return [];
          var ids = await Promise.resolve(h.like({ operation: 'list' }));
          if (!Array.isArray(ids) || ids.length === 0) return [];
          if (h.songDetails) {
            var details = await Promise.resolve(h.songDetails({ ids: ids.slice(0, 100) }));
            return (Array.isArray(details) ? details : []).map(mapSong).filter(Boolean);
          }
          return [];
        }
      };
    }
    return caps;
  }

  var unifiedCaps = {};

  globalThis.__codaBoot = async function () {
    var exported = loadModule(meta.mainEntry);
    var h = (exported && exported.handlers) || registeredHandlers || {};
    unifiedCaps = buildUnifiedCaps(h);
    rpc.syncCall('register_source', {
      id: meta.id,
      capabilities: Object.keys(unifiedCaps),
      foreignSongs: false
    });
    return JSON.stringify({ ok: true });
  };

  globalThis.__codaInvoke = async function (_sourceId, capability, method, argsJson) {
    var cap = unifiedCaps[capability];
    if (!cap) throw new Error('QPlayer 插件不支持能力: ' + capability);
    var fn = cap[method];
    if (typeof fn !== 'function') throw new Error('能力未实现方法: ' + capability + '.' + method);
    var args = JSON.parse(argsJson || '[]');
    var result = await Promise.resolve(fn.apply(cap, args));
    return JSON.stringify({ ok: result === undefined ? null : result });
  };

  globalThis.__codaInspectAuth = async function () {
    var auth = unifiedCaps['auth@1'];
    if (!auth) return JSON.stringify({ ok: { supported: false } });
    var qrChannels = [];
    var hasQr = false;
    var hasCookie = false;
    try {
      var ms = await auth._qplugMethods();
      for (var i = 0; i < ms.length; i++) {
        var m = ms[i];
        var t = String(m.type || '').toLowerCase();
        if (t === 'qr') {
          hasQr = true;
          qrChannels.push({ id: m.id, name: m.label || m.id, prompt: m.instructions || '' });
        } else if (t === 'credential' || t === 'web') {
          hasCookie = true;
        }
      }
    } catch (_e) {}
    return JSON.stringify({
      ok: {
        supported: true,
        qr: hasQr,
        sms: false,
        cookie: hasCookie,
        qrChannels: qrChannels,
        hasProfile: true,
        hasMembership: false,
        hasValidate: false,
        hasCredentialLogin: !!(auth.credentialLogin),
        hasRestoreSession: !!(auth.restoreSession),
        hasLogout: true,
        hasRevoke: false,
        hasLibrary: !!(unifiedCaps['library@1']),
        supportsSetLiked: typeof (unifiedCaps['library@1'] || {}).setLiked === 'function'
      }
    });
  };
})();
"#;

/// 洛雪自定义音源脚本 (globalThis.lx) 兼容沙盒垫片。
pub const LX_SHIM_JS: &str = r#"
(function () {
  var rpc = globalThis.__codaRpc;
  var meta = rpc.syncCall('get_manifest_info', {});
  var requestHandler = null;
  var sources, complete;
  var ready = new Promise(function (resolve) { complete = resolve; });
  function checkReady() {
    if (sources && typeof requestHandler === 'function') complete();
  }
  var EVENT_NAMES = { request: 'request', inited: 'inited', updateAlert: 'updateAlert' };

  var lx = {
    EVENT_NAMES: EVENT_NAMES,
    version: '2.0.0',
    env: 'desktop',
    currentScriptInfo: {
      name: meta.name || 'custom-lx',
      description: meta.description || '',
      version: meta.version || '1.0.0',
      author: meta.author || '',
      rawScript: meta.rawScript || ''
    },
    on: function (event, handler) {
      if (event === EVENT_NAMES.request) {
        requestHandler = handler;
        checkReady();
      }
      return Promise.resolve();
    },
    send: function (event, data) {
      if (event === EVENT_NAMES.inited && data && data.sources && !sources) {
        sources = Object.create(null);
        for (const [id, spec] of Object.entries(data.sources)) {
          if (!spec || (spec.type && spec.type !== 'music') ||
              !Array.isArray(spec.actions) || !spec.actions.includes('musicUrl')) continue;
          const tiers = spec.qualitys ?? spec.qualities ?? ['320k'];
          if (Array.isArray(tiers)) sources[id] = tiers;
        }
        checkReady();
      }
      return Promise.resolve();
    },
    request: function (url, options, callback) {
      var opts = options || {};
      var cb = typeof options === 'function' ? options : callback;
      var cancelled = false;
      rpc.asyncCall('lx_http', {
        url: String(url),
        method: opts.method || 'GET',
        headers: opts.headers || {},
        body: opts.body !== undefined ? opts.body : null,
        form: opts.form,
        timeout: opts.timeout || 6000
      }).then(function (res) {
        if (cancelled || typeof cb !== 'function') return;
        cb(null, { statusCode: res.statusCode, headers: res.headers || {}, body: res.body }, res.body);
      }, function (err) {
        if (cancelled || typeof cb !== 'function') return;
        cb(err, { statusCode: 0, headers: {}, body: null }, null);
      });
      return function () { cancelled = true; };
    },
    utils: {
      crypto: {
        md5: function (s) { return rpc.syncCall('crypto_hash', { alg: 'md5', data: String(s), output: 'hex' }); },
        randomBytes: function (n) { return rpc.b64ToBytes(rpc.syncCall('crypto_random', { len: n || 16 }).base64); },
        aesEncrypt: function (buf, mode, key, iv) {
          var m = String(mode || 'aes-128-cbc').toLowerCase();
          var cipherMode = m.indexOf('ecb') >= 0 ? 'ecb' : (m.indexOf('ctr') >= 0 ? 'ctr' : 'cbc');
          var res = rpc.syncCall('crypto_sym', { family: 'aes', encrypt: true, data: rpc.toHostBytes(buf), key: rpc.toHostBytes(key), mode: cipherMode, iv: iv ? rpc.toHostBytes(iv) : null, padding: true, output: 'bytes' });
          return rpc.b64ToBytes(res.base64);
        },
        rsaEncrypt: function (buf, key) {
          var res = rpc.syncCall('crypto_rsa', { data: rpc.toHostBytes(buf), publicKey: String(key), padding: 'none', output: 'bytes' });
          return rpc.b64ToBytes(res.base64);
        }
      },
      buffer: {
        from: function (input, enc) { return Buffer.from(input, enc); },
        bufToString: function (buf, enc) {
          var e = String(enc || 'utf8').toLowerCase();
          if (e === 'hex') return rpc.syncCall('codec_hex_encode', { data: rpc.toHostBytes(buf) });
          if (e === 'base64') return rpc.syncCall('codec_b64_bytes', { data: rpc.toHostBytes(buf), url: false });
          return rpc.syncCall('codec_utf8_decode', { data: rpc.toHostBytes(buf) });
        }
      },
      zlib: {
        inflate: function (buf) { return Promise.resolve(rpc.b64ToBytes(rpc.syncCall('codec_inflate', { data: rpc.toHostBytes(buf), format: 'zlib' }).base64)); },
        deflate: function (buf) { return Promise.resolve(rpc.b64ToBytes(rpc.syncCall('codec_deflate', { data: rpc.toHostBytes(buf), format: 'zlib' }).base64)); }
      }
    }
  };

  globalThis.lx = lx;

  globalThis.__lxBoot = async function (code) {
    // 独立函数作用域避免与脚本内 const lx 声明冲突。等待异步注册完成。
    var fn;
    try { fn = new Function(code); } catch (_) { return 'syntax'; }
    await fn();
    await ready;
    return JSON.stringify(sources);
  };

  globalThis.__lxResolve = async function (source, quality, musicInfoJson) {
    if (typeof requestHandler !== 'function') return JSON.stringify({ ok: null });
    var musicInfo = JSON.parse(musicInfoJson || '{}');
    var url = await Promise.resolve(requestHandler({
      source: source,
      action: 'musicUrl',
      info: { type: quality, musicInfo: musicInfo }
    }));
    if (url && typeof url === 'object') url = url.url;
    return typeof url === 'string' && url.length <= 2048 ? url : '';
  };
})();
"#;
