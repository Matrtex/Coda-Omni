// Android 端单个 .codaplugin 插件的 QuickJS 隔离沙盒宿主：承载同步密码学/存储/Cookie 与异步 HTTP RPC。

package dev.codaomni.shared

import com.dokar.quickjs.QuickJs
import com.dokar.quickjs.binding.asyncFunction
import com.dokar.quickjs.binding.function
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URI
import java.util.Base64
import java.util.UUID

internal data class RegisteredSourceMeta(
    val id: String,
    val capabilities: Set<String>,
    val foreignSongs: Boolean,
)

internal class QuickJsPluginHost(
    val plugin: InstalledLocalPlugin,
    private var storage: DirectStorage,
    private val inlineCode: String? = null,
    internal var native: PluginNativeBridge = PluginNativeBridge(plugin, storage),
) {
    private val mutex = Mutex()
    val sessionMutex = Mutex()
    val searchCache = java.util.concurrent.ConcurrentHashMap<String, CachedSourceSearch>()
    @Volatile var sessionRestored = false
    @Volatile var invalidated = false
        private set
    @Volatile var qrKey = ""

    suspend fun attachStorage(target: DirectStorage) = mutex.withLock {
        native.close()
        native = PluginNativeBridge(plugin, target)
        storage = target
        saveCookies()
        saveKv()
        saveSecrets()
    }

    fun invalidate() {
        invalidated = true
        cancelPlayback()
    }
    fun cancelPlayback() {
        mediaRequest?.cancel()
        mediaStore.closeStreams()
    }
    fun checkCurrent() = check(!invalidated) { "音源已停用或会话已变更" }
    // QuickJS 在自己的协程中执行宿主回调，不能依赖回调继承调用方的 Job。
    @Volatile private var warming = false
    @Volatile private var mediaRequest: Job? = null
    @Volatile private var qjs: QuickJs? = null
    private val sources = linkedMapOf<String, RegisteredSourceMeta>()
    private val timers = java.util.concurrent.ConcurrentHashMap<Int, CompletableDeferred<Unit>>()
    private val cookies = mutableListOf<JSONObject>()
    private val kvMap = linkedMapOf<String, Any?>()
    private val secretsMap = linkedMapOf<String, String>()
    private val recentBodies = object : LinkedHashMap<String, ByteArray>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ByteArray>?): Boolean = size > 12
    }
    private val mediaStore = PluginMediaStore(
        plugin.id,
        storage.getPluginsDir() ?: File(System.getProperty("java.io.tmpdir"), "coda-omni-plugins"),
    )
    private val deviceId: String = loadOrCreateDeviceId()

    init {
        loadPersistedState()
    }
    val registeredSources: List<RegisteredSourceMeta>
        get() = sources.values.toList()
    fun hasCapability(sourceId: String, cap: String): Boolean =
        sources[sourceId]?.capabilities?.contains(cap) == true

    suspend fun ensureBooted() {
        // 已启动的宿主只在执行脚本时排队，避免查找和调用各自再等一次前序网络请求。
        checkCurrent()
        if (qjs != null) return
        mutex.withLock {
            checkCurrent()
            if (qjs == null) withContext(Dispatchers.IO) { boot() }
        }
    }

    private suspend fun boot() {
        val entryFile = File(plugin.dirPath, plugin.entry)
        if (inlineCode == null && !entryFile.isFile) throw IllegalStateException("插件入口文件缺失：${plugin.entry}")
        val code = inlineCode ?: entryFile.readText(Charsets.UTF_8)

        val runtime = QuickJs.create(Dispatchers.IO)
        runtime.memoryLimit = 128L * 1024L * 1024L
        runtime.maxStackSize = 4L * 1024L * 1024L

        runtime.function("__host_sync") { args ->
            val op = args.getOrNull(0)?.toString().orEmpty()
            val payloadStr = args.getOrNull(1)?.toString().orEmpty()
            handleHostSync(op, payloadStr)
        }
        runtime.asyncFunction("__host_async") { args ->
            val op = args.getOrNull(0)?.toString().orEmpty()
            val payloadStr = args.getOrNull(1)?.toString().orEmpty()
            handleHostAsync(op, payloadStr, mediaRequest)
        }

        try {
            runtime.evaluate<Any?>(PluginShimJs.BASE_POLYFILL_JS, "coda_polyfill.js")
            runtime.evaluate<Any?>(PluginShimJs.CODA_SHIM_JS, "coda_shim.js")
            val quotedCode = JSONObject.quote(code)
            val parsed = evalAsyncJson(runtime, "globalThis.__codaBoot($quotedCode)", "${plugin.id}_boot.js")
            if (parsed.has("__err")) {
                throw IllegalStateException(parsed.optString("message", parsed.optString("__err")))
            }
            qjs = runtime
        } catch (t: Throwable) {
            runCatching { runtime.close() }
            throw t
        }
    }

    suspend fun invoke(sourceId: String, capability: String, method: String, args: JSONArray = JSONArray(), started: (() -> Unit)? = null): Any? {
        currentCoroutineContext().ensureActive()
        ensureBooted()
        return mutex.withLock {
            checkCurrent()
            val caller = currentCoroutineContext()
            caller.ensureActive()
            started?.invoke()
            val runtime = qjs ?: throw IllegalStateException("插件沙盒未就绪")
            val expr = "globalThis.__codaInvoke(${JSONObject.quote(sourceId)}, ${JSONObject.quote(capability)}, ${JSONObject.quote(method)}, ${JSONObject.quote(args.toString())})"
            val signal = if (isMediaRead(capability, method)) Job(caller[Job]) else null
            val parsed = try {
                // 保持沙盒独占直到旧 Promise 处理完取消，登录和写操作不随媒体任务中断。
                withContext(NonCancellable + Dispatchers.IO) {
                    caller.ensureActive()
                    warming = capability == "playback.audio@1" && method == "prefetchTrack"
                    mediaRequest = signal
                    evalAsyncJson(runtime, expr, "${plugin.id}_invoke.js")
                }
            } finally {
                warming = false
                if (capability == "playback.audio@1" && method in setOf("getAudioSource", "resolve")) {
                    withContext(NonCancellable) { native.discardUnpublished() }
                }
                mediaRequest = null
                signal?.complete()
                caller.ensureActive()
            }
            if (parsed.has("__err")) {
                throw IllegalStateException(parsed.optString("message", parsed.optString("__err")))
            }
            checkCurrent()
            val ok = parsed.opt("ok")
            if (ok === JSONObject.NULL) null else ok
        }
    }
    suspend fun inspectAuth(sourceId: String): JSONObject {
        ensureBooted()
        return mutex.withLock {
            val runtime = qjs ?: return@withLock JSONObject().put("supported", false)
            val expr = "globalThis.__codaInspectAuth(${JSONObject.quote(sourceId)})"
            val parsed = evalAsyncJson(runtime, expr, "${plugin.id}_auth.js")
            parsed.optJSONObject("ok") ?: JSONObject().put("supported", false)
        }
    }

    private suspend fun evalAsyncJson(runtime: QuickJs, promiseExpr: String, fileName: String): JSONObject {
        val runner = """
            globalThis.__coda_res = { raw: null };
            (function (slot) {
              Promise.resolve($promiseExpr).then(
                function (v) {
                  slot.raw = typeof v === 'string' ? v : JSON.stringify({ ok: v === undefined ? null : v });
                },
                function (e) {
                  slot.raw = JSON.stringify({ __err: (e && e.name) || 'Error', message: (e && e.message) || String(e) });
                }
              );
            })(globalThis.__coda_res);
            undefined;
        """.trimIndent()
        runtime.evaluate<Any?>(runner, fileName)
        val raw = runtime.evaluate<String?>("globalThis.__coda_res.raw", "${fileName}_res.js")
            ?: throw IllegalStateException("插件沙盒未返回结果")
        return JSONObject(raw)
    }

    suspend fun close() = mutex.withLock {
        invalidate()
        mediaStore.close()
        native.close()
        runCatching { qjs?.close() }
        qjs = null
    }

    private fun handleHostSync(op: String, payloadStr: String): String {
        return try {
            val p = if (payloadStr.isBlank()) JSONObject() else JSONObject(payloadStr)
            val res: Any? = when (op) {
                "log" -> true
                "timer_start" -> {
                    timers[p.getInt("id")] = CompletableDeferred()
                    true
                }
                "timer_cancel" -> timers[p.getInt("id")]?.complete(Unit) ?: false
                "get_manifest_info" -> JSONObject()
                    .put("id", plugin.id)
                    .put("version", plugin.version)
                    .put("deviceId", deviceId)
                    .put("locales", runCatching { JSONObject(plugin.localesJson) }.getOrDefault(JSONObject()))
                "register_source" -> {
                    val sid = p.optString("id").trim()
                    val capsArr = p.optJSONArray("capabilities") ?: JSONArray()
                    val caps = buildSet {
                        for (i in 0 until capsArr.length()) {
                            val c = capsArr.optString(i).trim()
                            if (c.isNotEmpty()) add(c)
                        }
                    }
                    if (sid.isNotEmpty()) {
                        sources[sid] = RegisteredSourceMeta(sid, caps, p.optBoolean("foreignSongs", false))
                    }
                    true
                }
                "cookie_list" -> listCookies(p.optString("domain").ifBlank { null })
                "cookie_get" -> getCookie(p.optString("name"), p.optString("domain").ifBlank { null })
                "cookie_set" -> {
                    p.optJSONObject("cookie")?.let { setCookie(it) }
                    true
                }
                "cookie_remove" -> {
                    removeCookies(p.optString("name").ifBlank { null }, p.optString("domain").ifBlank { null })
                    true
                }
                "cookie_clear" -> {
                    synchronized(cookies) {
                        cookies.clear()
                        saveCookies()
                    }
                    true
                }
                "storage_get" -> {
                    val k = p.optString("key")
                    synchronized(kvMap) {
                        if (kvMap.containsKey(k)) JSONObject().put("found", true).put("value", kvMap[k])
                        else JSONObject().put("found", false)
                    }
                }
                "storage_set" -> {
                    val k = p.optString("key")
                    synchronized(kvMap) {
                        kvMap[k] = p.opt("value")
                        saveKv()
                    }
                    true
                }
                "storage_remove" -> {
                    synchronized(kvMap) {
                        kvMap.remove(p.optString("key"))
                        saveKv()
                    }
                    true
                }
                "storage_keys" -> synchronized(kvMap) { JSONArray(kvMap.keys.toList()) }
                "secret_get" -> synchronized(secretsMap) { secretsMap[p.optString("slot")] ?: JSONObject.NULL }
                "secret_set" -> {
                    val slot = p.optString("slot")
                    val value = p.optString("value")
                    synchronized(secretsMap) {
                        secretsMap[slot] = value
                        saveSecrets()
                    }
                    true
                }
                "secret_remove" -> {
                    synchronized(secretsMap) {
                        secretsMap.remove(p.optString("slot"))
                        saveSecrets()
                    }
                    true
                }
                "fetch_body_b64" -> {
                    val bid = p.optString("id")
                    val bytes = synchronized(recentBodies) { recentBodies[bid] }
                    if (bytes != null) Base64.getEncoder().encodeToString(bytes) else ""
                }
                else -> mediaStore.handleSyncOp(op, p)
                    ?: PluginCryptoOps.handleSyncOp(op, p)
                    ?: throw IllegalArgumentException("未知宿主同步操作: $op")
            }
            JSONObject().put("ok", res ?: JSONObject.NULL).toString()
        } catch (t: Throwable) {
            JSONObject().put("__err", t.javaClass.simpleName).put("message", t.message ?: t.toString()).toString()
        }
    }

    private suspend fun handleHostAsync(op: String, payloadStr: String, signal: Job?): String = withContext(Dispatchers.IO) {
        try {
            signal?.ensureActive()
            val p = if (payloadStr.isBlank()) JSONObject() else JSONObject(payloadStr)
            if (warming && (op.startsWith("native_") || op == "media_stream_publish")) {
                if (op == "native_is_available") return@withContext """{"ok":false}"""
                throw PluginNativeException("unsupported_op", "预热不能占用播放原生进程")
            }
            val res: Any = when (op) {
                "sleep" -> {
                    val ms = p.optLong("ms", 0L).coerceIn(0L, 30_000L)
                    // 取消后拒绝定时器，防止退避回调立即执行并反复重试。
                    val id = p.getInt("id")
                    val timer = timers.getValue(id)
                    val listener = signal?.invokeOnCompletion { timer.complete(Unit) }
                    try {
                        withTimeoutOrNull(ms) { timer.await() }
                    } finally {
                        listener?.dispose()
                        timers.remove(id)
                    }
                    signal?.ensureActive()
                    true
                }
                "media_stream_publish" -> mediaStore.publish(this@QuickJsPluginHost, p)
                "coda_fetch" -> performPluginFetch(p, signal)
                else -> native.dispatch(op, p, signal)
                    ?: throw IllegalArgumentException("未知宿主异步操作: $op")
            }
            JSONObject().put("ok", res).toString()
        } catch (t: Throwable) {
            if (signal?.isCancelled == true) {
                JSONObject().put("__err", "cancelled").put("code", "cancelled").put("message", "当前曲目请求已取消").toString()
            } else {
                val err = JSONObject().put("__err", t.javaClass.simpleName).put("message", t.message ?: t.toString())
                if (t is PluginNativeException) err.put("code", t.code)
                err.toString()
            }
        }
    }

    private suspend fun performPluginFetch(p: JSONObject, signal: Job?): JSONObject {
        var rawUrl = p.optString("url").trim()
        val queryObj = p.optJSONObject("query")
        if (queryObj != null && queryObj.length() > 0) {
            val pairs = mutableListOf<String>()
            val keys = queryObj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val v = queryObj.opt(k)
                if (v != null && v !== JSONObject.NULL) {
                    pairs.add("${DirectHttp.urlEncode(k)}=${DirectHttp.urlEncode(v.toString())}")
                }
            }
            if (pairs.isNotEmpty()) {
                rawUrl += (if ('?' in rawUrl) "&" else "?") + pairs.joinToString("&")
            }
        }

        val method = p.optString("method", "GET").uppercase()
        val headers = linkedMapOf<String, String>()
        p.optJSONObject("headers")?.let { hObj ->
            val keys = hObj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                headers[k] = hObj.optString(k)
            }
        }
        val ua = p.optString("userAgent").ifBlank { null }
        if (ua != null) headers["User-Agent"] = ua

        val useCookies = p.optBoolean("cookies", true)
        val parsedUri = runCatching { URI(rawUrl) }.getOrNull()
        val host = parsedUri?.host.orEmpty()
        if (useCookies && host.isNotEmpty()) {
            val jarHeader = buildCookieHeaderForHost(host)
            if (jarHeader.isNotEmpty()) {
                val existingKey = headers.keys.firstOrNull { it.equals("cookie", ignoreCase = true) }
                headers[existingKey ?: "Cookie"] = if (existingKey != null) {
                    DirectHttp.mergeCookies(jarHeader, headers[existingKey].orEmpty())
                } else {
                    jarHeader
                }
            }
        }

        var contentType: String? = null
        var bodyBytes: ByteArray? = null
        when {
            p.has("json") && !p.isNull("json") -> {
                contentType = "application/json; charset=utf-8"
                bodyBytes = p.opt("json")?.toString().orEmpty().toByteArray(Charsets.UTF_8)
            }
            p.has("form") && !p.isNull("form") -> {
                contentType = "application/x-www-form-urlencoded; charset=utf-8"
                val formRaw = p.opt("form")
                val formStr = if (formRaw is JSONObject) {
                    val parts = mutableListOf<String>()
                    val ks = formRaw.keys()
                    while (ks.hasNext()) {
                        val k = ks.next()
                        parts.add("${DirectHttp.urlEncode(k)}=${DirectHttp.urlEncode(formRaw.optString(k))}")
                    }
                    parts.joinToString("&")
                } else {
                    formRaw?.toString().orEmpty()
                }
                bodyBytes = formStr.toByteArray(Charsets.UTF_8)
            }
            p.has("bodyBase64") && !p.isNull("bodyBase64") -> {
                bodyBytes = DirectHttp.base64Decode(p.optString("bodyBase64"))
            }
        }

        val followRedirects = !p.optString("redirect", "follow").equals("manual", ignoreCase = true)
        val insecureLocalTls = p.optBoolean("insecureLocalTls", false)
        val timeout = p.optInt("timeout", 12_000).coerceIn(2_000, 30_000)

        val resp = DirectHttp.awaitPluginRequest(signal) { onOpen ->
            DirectHttp.send(
                method = method,
                url = rawUrl,
                contentType = contentType,
                bodyBytes = bodyBytes,
                headers = headers,
                connectTimeoutMs = minOf(timeout, 6_000),
                readTimeoutMs = timeout,
                followRedirects = followRedirects,
                insecureLocalTls = insecureLocalTls,
                onOpen = onOpen,
            )
        } ?: throw IllegalStateException("网络请求失败：$rawUrl")
        signal?.ensureActive()

        if (useCookies && host.isNotEmpty() && resp.setCookieLines.isNotEmpty()) {
            ingestSetCookies(host, resp.setCookieLines)
        }

        val respHeadersJson = JSONObject()
        resp.headers.forEach { (k, v) -> respHeadersJson.put(k, v) }
        val setCookiesArr = JSONArray()
        resp.setCookieLines.forEach { setCookiesArr.put(it) }
        val bodyId = UUID.randomUUID().toString()
        synchronized(recentBodies) { recentBodies[bodyId] = resp.bytes }
        return JSONObject()
            .put("status", resp.code)
            .put("statusText", resp.statusText)
            .put("url", resp.finalUrl)
            .put("redirected", resp.finalUrl != rawUrl)
            .put("headers", respHeadersJson)
            .put("setCookies", setCookiesArr)
            .put("bodyId", bodyId)
            .put("text", resp.text)
    }

    private fun domainMatches(cookieDomain: String, host: String): Boolean {
        val d = cookieDomain.trim().trimStart('.').lowercase()
        val h = host.trim().lowercase()
        if (d.isEmpty() || h.isEmpty()) return true
        return h == d || h.endsWith(".$d")
    }

    private fun buildCookieHeaderForHost(host: String): String = synchronized(cookies) {
        cookies.mapNotNull { c ->
            val dom = c.optString("domain")
            val name = c.optString("name")
            val value = c.optString("value")
            if (name.isNotEmpty() && value.isNotEmpty() && (dom.isEmpty() || domainMatches(dom, host))) {
                "$name=$value"
            } else {
                null
            }
        }.joinToString("; ")
    }

    private fun ingestSetCookies(defaultHost: String, lines: List<String>) = synchronized(cookies) {
        for (line in lines) {
            val parts = line.split(';')
            val pair = parts.firstOrNull()?.trim() ?: continue
            val eq = pair.indexOf('=')
            if (eq <= 0) continue
            val name = pair.substring(0, eq).trim()
            val value = pair.substring(eq + 1).trim()
            var domain = defaultHost
            for (attr in parts.drop(1)) {
                val a = attr.trim()
                if (a.startsWith("domain=", ignoreCase = true)) {
                    domain = a.substringAfter('=').trim().trimStart('.')
                }
            }
            if (name.isNotEmpty()) {
                cookies.removeAll { it.optString("name") == name && it.optString("domain").equals(domain, true) }
                if (value.isNotEmpty()) {
                    cookies.add(JSONObject().put("name", name).put("value", value).put("domain", domain))
                }
            }
        }
        saveCookies()
    }

    private fun listCookies(domain: String?): JSONArray = synchronized(cookies) {
        val arr = JSONArray()
        for (c in cookies) {
            if (domain == null || domainMatches(c.optString("domain"), domain)) arr.put(c)
        }
        arr
    }

    private fun getCookie(name: String, domain: String?): Any = synchronized(cookies) {
        cookies.firstOrNull { c ->
            c.optString("name") == name && (domain == null || domainMatches(c.optString("domain"), domain))
        }?.optString("value") ?: JSONObject.NULL
    }

    private fun setCookie(obj: JSONObject): Unit = synchronized(cookies) {
        val name = obj.optString("name").trim()
        val domain = obj.optString("domain").trim().trimStart('.')
        if (name.isEmpty()) return
        cookies.removeAll { it.optString("name") == name && it.optString("domain").equals(domain, true) }
        cookies.add(
            JSONObject()
                .put("name", name)
                .put("value", obj.optString("value"))
                .put("domain", domain)
                .put("path", obj.optString("path", "/")),
        )
        saveCookies()
    }

    private fun removeCookies(name: String?, domain: String?) = synchronized(cookies) {
        cookies.removeAll { c ->
            (name == null || c.optString("name") == name) &&
                (domain == null || domainMatches(c.optString("domain"), domain))
        }
        saveCookies()
    }

    private fun loadPersistedState() {
        runCatching {
            val rawC = storage.getString("coda_plugin_cookies_${plugin.stateId}") ?: "[]"
            val arr = JSONArray(rawC)
            for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { cookies.add(it) }
        }
        runCatching {
            val rawKv = storage.getString("coda_plugin_kv_${plugin.stateId}") ?: "{}"
            val obj = JSONObject(rawKv)
            val ks = obj.keys()
            while (ks.hasNext()) {
                val k = ks.next()
                kvMap[k] = obj.opt(k)
            }
        }
        runCatching {
            val rawSec = storage.getString("coda_plugin_sec_${plugin.stateId}") ?: "{}"
            val obj = JSONObject(rawSec)
            val ks = obj.keys()
            while (ks.hasNext()) {
                val k = ks.next()
                secretsMap[k] = obj.optString(k)
            }
        }
    }

    private fun saveCookies() {
        val arr = JSONArray()
        cookies.forEach { arr.put(it) }
        storage.putString("coda_plugin_cookies_${plugin.stateId}", arr.toString())
    }

    private fun saveKv() {
        val obj = JSONObject()
        kvMap.forEach { (k, v) -> obj.put(k, v ?: JSONObject.NULL) }
        storage.putString("coda_plugin_kv_${plugin.stateId}", obj.toString())
    }

    private fun saveSecrets() {
        val obj = JSONObject()
        secretsMap.forEach { (k, v) -> obj.put(k, v) }
        storage.putString("coda_plugin_sec_${plugin.stateId}", obj.toString())
    }

    private fun loadOrCreateDeviceId(): String {
        val k = "coda_device_id_v1"
        val existing = storage.getString(k)?.trim().orEmpty()
        if (existing.isNotEmpty()) return existing
        val id = UUID.randomUUID().toString().replace("-", "")
        storage.putString(k, id)
        return id
    }
}
