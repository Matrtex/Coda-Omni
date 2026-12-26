// 洛雪音源导入、能力检查与本地沙盒生命周期；远程模式只提交到选定的 Bridge。
package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

data class LxSource(
    val id: String,
    val name: String,
    val version: String,
    val enabled: Boolean,
    val platforms: List<String>,
    val error: String? = null,
)

private fun JSONObject.asLxSource(): LxSource {
    val codes = optJSONArray("supportedPlatforms") ?: JSONArray()
    return LxSource(
        getString("id"), optCleanString("name", "洛雪音源"), optCleanString("version", "1.0.0"),
        optBoolean("enabled", true), (0 until codes.length()).map { codes.getString(it) },
        optCleanStringOrNull("lastError"),
    )
}

private fun lxError(message: String): String = when {
    "SyntaxError" in message || "语法" in message -> "脚本语法错误，请检查文件是否完整"
    "musicUrl" in message || "inited" in message || "能力" in message -> "脚本缺少初始化声明或 musicUrl 请求能力"
    else -> "脚本初始化失败，请检查洛雪接口兼容性"
}

suspend fun BridgeApiClient.importLxScript(code: String, filename: String = "custom-lx.js"): AuthActionResult =
    withContext(Dispatchers.IO) {
        if (code.isBlank() || code.toByteArray().size > 2 * 1024 * 1024) {
            return@withContext AuthActionResult(false, message = "请选择非空且不超过 2 MB 的 JS 脚本")
        }
        if (hasConfiguredBridge && !remoteBridgeOnline) {
            return@withContext AuthActionResult(false, message = "Bridge 不可达，请重连或清空地址后在本机导入")
        }
        val remote = remoteBridgeOnline
        try {
            val source = if (remote) {
                val body = JSONObject().put("code", code).put("filename", filename)
                val (status, json) = requestRaw("POST", "/api/lx-sources", body.toString(), expectedBaseUrl = baseUrl)
                if (status !in 200..299) {
                    val detail = if (status == 400) lxError(json.optString("error")) else "Bridge 导入失败（HTTP $status）"
                    return@withContext AuthActionResult(false, message = detail)
                }
                json.getJSONObject("source").asLxSource()
            } else lxSources.install(code, filename)
            pluginEngine.playbackCache.invalidate()
            when {
                source.error != null -> AuthActionResult(false, message = lxError(source.error))
                source.platforms.isEmpty() -> AuthActionResult(false, message = lxError("inited"))
                else -> AuthActionResult(true, message = "已注册 ${source.name} v${source.version}")
            }
        } catch (e: Exception) {
            currentCoroutineContext().ensureActive()
            AuthActionResult(false, message = if (remote) "Bridge 不可达或响应无效，请检查连接" else lxError(e.message.orEmpty()))
        }
    }

suspend fun BridgeApiClient.listLxSources(): List<LxSource> = withContext(Dispatchers.IO) {
    if (!hasConfiguredBridge) return@withContext lxSources.list()
    check(remoteBridgeOnline)
    val sources = request("GET", "/api/lx-sources", expectedBaseUrl = baseUrl).getJSONArray("sources")
    (0 until sources.length()).map { sources.getJSONObject(it).asLxSource() }
}

// enabled 为 null 表示移除。
suspend fun BridgeApiClient.changeLxSource(id: String, enabled: Boolean?) = withContext(Dispatchers.IO) {
    require(id.matches(Regex("[A-Za-z0-9._-]+")))
    if (!hasConfiguredBridge) {
        lxSources.change(id, enabled)
        pluginEngine.playbackCache.invalidate()
    } else {
        check(remoteBridgeOnline)
        val path = "/api/lx-sources/$id"
        if (enabled == null) request("DELETE", path, expectedBaseUrl = baseUrl)
        else request("PATCH", path, JSONObject().put("enabled", enabled).toString(), expectedBaseUrl = baseUrl)
    }
    Unit
}

internal class LxRegistry(private val storage: DirectStorage) {
    private val lock = Mutex()
    private val index = "coda_lx_sources_v1"
    private val runtimes = mutableMapOf<String, QuickJsPluginHost>()

    private fun records() = JSONArray(storage.getString(index) ?: "[]")

    fun list(): List<LxSource> = records().let { arr ->
        (0 until arr.length()).map { arr.getJSONObject(it).asLxSource() }
    }

    private suspend fun boot(id: String, code: String): QuickJsPluginHost {
        val rec = InstalledLocalPlugin(id, id, id, "1", "", "", id, "", "", null, false, 0, id, "enabled", "", "{}")
        // 脚本只接收曲目元数据，Cookie、密钥与插件账号隔离。
        val host = QuickJsPluginHost(rec, MemoryDirectStorage(), lxAdapter(code))
        try {
            host.ensureBooted()
            check(host.registeredSources.isNotEmpty()) { "缺少 musicUrl" }
            return host
        } catch (e: Throwable) {
            withContext(NonCancellable) { host.close() }
            throw e
        }
    }

    suspend fun install(code: String, filename: String): LxSource = lock.withLock {
        val id = "lx-" + DirectHttp.sha256Hex(code.toByteArray()).take(24)
        fun header(tag: String) = code.lineSequence().take(40).map { it.trimStart(' ', '/', '*') }
            .firstOrNull { it.startsWith("@$tag ") }?.substringAfter(' ')?.trim()?.take(96)?.ifBlank { null }
        val host = boot(id, code)
        val record = JSONObject().put("id", id).put("name", header("name") ?: filename)
            .put("version", header("version") ?: "1.0.0").put("enabled", true)
            .put("supportedPlatforms", JSONArray(host.registeredSources.map { it.id }))
        val entries = records()
        val pos = list().indexOfFirst { it.id == id }
        if (pos >= 0) entries.put(pos, record) else entries.put(record)
        storage.putString(id, code)
        storage.putString(index, entries.toString())
        runtimes.put(id, host)?.close()
        record.asLxSource()
    }

    suspend fun change(id: String, enabled: Boolean?) = lock.withLock {
        val entries = records()
        val pos = list().indexOfFirst { it.id == id }
        require(pos >= 0)
        if (enabled == null) {
            entries.remove(pos)
            storage.remove(id)
        } else entries.getJSONObject(pos).put("enabled", enabled)
        storage.putString(index, entries.toString())
        if (enabled != true) runtimes.remove(id)?.let { it.invalidate(); it.close() }
    }

    suspend fun resolve(song: SongModel, quality: String): ResolvedAudioModel? {
        val data = songToPluginJson(song)
        val source = data.optJSONObject("data")?.optCleanStringOrNull("lxSource") ?: song.sourceId
        val type = when (quality) {
            "standard" -> "128k"
            "higher" -> "192k"
            "lossless" -> "flac"
            "hires", "jyeffect", "sky", "jymaster" -> "flac24bit"
            "exhigh" -> "320k"
            else -> quality
        }
        for (entry in list().filter { it.enabled && source in it.platforms }) {
            val url = runCatching {
                val host = lock.withLock {
                    check(entry in list())
                    runtimes.getOrPut(entry.id) { boot(entry.id, storage.getString(entry.id).orEmpty()) }
                }
                host.invoke(source, "playback.audio@1", "getAudioSource", JSONArray().put(data).put(type)) as? String
            }.getOrNull()
            currentCoroutineContext().ensureActive()
            if (url != null && (url.startsWith("https://") || url.startsWith("http://"))) {
                return ResolvedAudioModel(url, MusicFormatters.formatQualityLabel(quality), qualityId = quality, sourceName = entry.name)
            }
        }
        return null
    }
}

private fun lxAdapter(code: String) = """
module.exports.activate = async function(coda) {
  let handler, sources;
  const buffer = {
    from: Buffer.from,
    bufToString(b, enc) {
      if (enc === 'base64') return coda.codec.base64.encode(b);
      if (enc === 'hex') return coda.codec.hex.encode(b);
      return coda.codec.utf8.decode(b);
    }
  };
  globalThis.lx = {
    env: 'mobile', version: '2.0.0', utils: {buffer},
    EVENT_NAMES: {request: 'request', inited: 'inited', updateAlert: 'updateAlert'},
    on(event, fn) { if (event === 'request') handler = fn; },
    send(event, data) { if (event === 'inited') sources = data.sources; },
    request(url, options, callback) {
      const opts = Object.assign({}, options, {cookies: false});
      if (opts.body && typeof opts.body === 'object') { opts.json = opts.body; delete opts.body; }
      let cancelled = false;
      coda.net.fetch(url, opts).then(async res => {
        let body = await res.text();
        try { body = JSON.parse(body); } catch (_) {}
        if (!cancelled) callback(null, Object.assign({}, res, {statusCode: res.status, body}), body);
      }, err => { if (!cancelled) callback(err); });
      return () => { cancelled = true; };
    }
  };
  let script;
  try { script = new Function(${JSONObject.quote(code)}); } catch (_) { throw Error('SyntaxError'); }
  await script();
  if (!sources || typeof handler !== 'function') throw Error('missing inited or musicUrl');
  for (const source of Object.keys(sources)) {
    const spec = sources[source];
    if (!Array.isArray(spec.actions) || !spec.actions.includes('musicUrl')) continue;
    coda.sources.register({id: source, capabilities: {'playback.audio@1': {
      async getAudioSource(song, type) {
        const musicInfo = Object.assign({id: song.id, songmid: song.id, name: song.title,
          singer: song.artists, interval: Math.round(song.durationMs / 1000)}, song.data);
        const value = await handler({source, action: 'musicUrl', info: {musicInfo, type}});
        return typeof value === 'string' ? value : value && value.url;
      }
    }}});
  }
};
""".trimIndent()
