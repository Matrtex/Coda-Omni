// Android 与 Wear OS 共享通用 HTTP 传输、Cookie 工具、编码工具与本地键值存储抽象（零商业平台逻辑）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLDecoder
import java.net.URLEncoder
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.X509Certificate
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager
import kotlin.coroutines.EmptyCoroutineContext

interface DirectStorage {
    fun getString(key: String): String?
    fun putString(key: String, value: String)
    fun remove(key: String)
    fun getPluginsDir(): File? = null
    fun nativeAbi(): String? = nativeServiceContext()?.let { processAbi() }
    fun nativeServiceContext(): android.content.Context? = null
    fun commitPluginIndex(value: String) {
        putString(PluginInstallJournal.INDEX, value)
        check(getString(PluginInstallJournal.INDEX) == value) { "插件索引未写入" }
    }
}

class MemoryDirectStorage(
    private val pluginsDir: File? = null,
) : DirectStorage {
    private val map = ConcurrentHashMap<String, String>()
    private val tempDir by lazy {
        pluginsDir ?: File(System.getProperty("java.io.tmpdir"), "coda-omni-mem-plugins-${System.nanoTime()}").apply {
            mkdirs()
        }
    }

    override fun getString(key: String): String? = map[key]
    override fun putString(key: String, value: String) {
        map[key] = value
    }

    override fun remove(key: String) {
        map.remove(key)
    }

    override fun getPluginsDir(): File = tempDir
}

internal data class DirectHttpResponse(
    val code: Int,
    val statusText: String,
    val finalUrl: String,
    val bytes: ByteArray,
    val headers: Map<String, String>,
    val setCookieLines: List<String>,
    val location: String?,
) {
    val text: String get() = bytes.toString(Charsets.UTF_8)
    val setCookies: String get() = setCookieLines.mapNotNull { raw ->
        val pair = raw.substringBefore(';').trim()
        if (pair.contains('=')) pair else null
    }.joinToString("; ")

    fun jsonOrNull(): JSONObject? = runCatching { JSONObject(text) }.getOrNull()
}

internal fun JSONObject.optCleanString(key: String, fallback: String = ""): String {
    if (isNull(key)) return fallback
    val v = optString(key, "").trim()
    return if (v.isEmpty() || v.equals("null", ignoreCase = true)) fallback else v
}

internal fun JSONObject.optCleanStringOrNull(key: String): String? = optCleanString(key).ifEmpty { null }

internal object DirectHttp {
    const val CHROME_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"

    private val localLoopbackSslFactory by lazy {
        val tm = arrayOf<TrustManager>(
            object : X509TrustManager {
                override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
                override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) = Unit
                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
            },
        )
        SSLContext.getInstance("TLS").apply { init(null, tm, SecureRandom()) }.socketFactory
    }

    fun isLoopbackHost(host: String?): Boolean {
        val h = host?.trim()?.lowercase().orEmpty()
        return h == "localhost" || h == "127.0.0.1" || h == "::1" || h.startsWith("localhost.")
    }

    fun urlEncode(value: String): String = URLEncoder.encode(value, "UTF-8").replace("+", "%20")

    fun urlDecode(value: String): String = runCatching { URLDecoder.decode(value, "UTF-8") }.getOrDefault(value)

    fun base64Encode(bytes: ByteArray): String = Base64.getEncoder().encodeToString(bytes)

    fun base64Decode(raw: String): ByteArray? = runCatching {
        val clean = raw.trim().replace("\n", "").replace("\r", "").replace('-', '+').replace('_', '/')
        val padded = when (clean.length % 4) {
            2 -> "$clean=="
            3 -> "$clean="
            else -> clean
        }
        Base64.getDecoder().decode(padded)
    }.getOrNull()

    fun probeAudioMeta(
        url: String,
        headers: Map<String, String> = emptyMap(),
        timeoutMs: Int = 1_800,
        onOpen: ((HttpURLConnection) -> Unit)? = null,
    ): Triple<Int, String, Long>? = runCatching {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = timeoutMs
            readTimeout = timeoutMs
            instanceFollowRedirects = true
            setRequestProperty("User-Agent", CHROME_UA)
            headers.forEach { (k, v) -> if (v.isNotEmpty()) setRequestProperty(k, v) }
            setRequestProperty("Range", "bytes=0-1")
            setRequestProperty("Accept-Encoding", "identity")
        }
        try {
            onOpen?.invoke(conn)
            val code = conn.responseCode
            val ct = conn.contentType.orEmpty().substringBefore(';').trim().lowercase()
            // 206 的 Content-Length 只代表分片；服务器忽略 Range 返回 200 时才是整曲大小。
            val len = if (code == 206) {
                conn.getHeaderField("Content-Range")?.substringAfter('/', "")?.trim()?.toLongOrNull() ?: 0L
            } else conn.contentLengthLong.coerceAtLeast(0L)
            Triple(code, ct, len)
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

    fun get(
        url: String,
        headers: Map<String, String> = emptyMap(),
        connectTimeoutMs: Int = 8_000,
        readTimeoutMs: Int = 12_000,
        followRedirects: Boolean = true,
        insecureLocalTls: Boolean = false,
    ): DirectHttpResponse? = send(
        method = "GET",
        url = url,
        contentType = null,
        bodyBytes = null,
        headers = headers,
        connectTimeoutMs = connectTimeoutMs,
        readTimeoutMs = readTimeoutMs,
        followRedirects = followRedirects,
        insecureLocalTls = insecureLocalTls,
    )

    /** 禁用自动重定向并逐跳校验 Location（协议、无凭据、安全主机/IP、最多 5 跳），防 30x 重定向 SSRF。 */
    fun sendSafeCatalog(
        url: String,
        allowLoopback: Boolean,
        connectTimeoutMs: Int = 12_000,
        readTimeoutMs: Int = 25_000,
        progress: ((Long, Long) -> Unit)? = null,
        maxHops: Int = 5,
    ): DirectHttpResponse? {
        var current = url.trim()
        for (hop in 0..maxHops) {
            if (!CommunityPluginDiscovery.isSafeCatalogUrl(current, allowLoopback)) {
                throw IllegalStateException("目标地址不允许（SSRF 防护）")
            }
            val resp = send(
                method = "GET",
                url = current,
                contentType = null,
                bodyBytes = null,
                connectTimeoutMs = connectTimeoutMs,
                readTimeoutMs = readTimeoutMs,
                followRedirects = false,
                progress = progress,
            ) ?: return null
            if (resp.code in 300..399 && !resp.location.isNullOrBlank()) {
                if (hop >= maxHops) throw IllegalStateException("重定向次数过多，已拒绝请求")
                val next = runCatching { java.net.URI(current).resolve(resp.location.trim()).toString() }
                    .getOrElse { throw IllegalStateException("重定向地址无效，已拒绝请求") }
                if (!CommunityPluginDiscovery.isSafeCatalogUrl(next, allowLoopback)) {
                    throw IllegalStateException("重定向目标地址不允许（SSRF 防护）")
                }
                current = next
                continue
            }
            return resp
        }
        throw IllegalStateException("重定向次数过多，已拒绝请求")
    }

    /** 系统的 disconnect 可能等待底层读锁。先唤醒宿主回调，再在后台关闭旧连接。 */
    suspend fun <T> awaitPluginRequest(
        signal: Job?,
        send: (onOpen: ((HttpURLConnection) -> Unit)?) -> T,
    ): T {
        if (signal == null) return send(null)
        signal.ensureActive()
        return suspendCancellableCoroutine { pending ->
            val listener = signal.invokeOnCompletion { cause ->
                if (cause != null) pending.cancel(cause)
            }
            Dispatchers.IO.dispatch(EmptyCoroutineContext) {
                val result = runCatching {
                    signal.ensureActive()
                    send { connection ->
                        pending.invokeOnCancellation {
                            Dispatchers.IO.dispatch(EmptyCoroutineContext) {
                                runCatching { connection.disconnect() }
                            }
                        }
                        signal.ensureActive()
                    }
                }
                listener.dispose()
                pending.resumeWith(result)
            }
        }
    }

    fun send(
        method: String,
        url: String,
        contentType: String?,
        bodyBytes: ByteArray?,
        headers: Map<String, String> = emptyMap(),
        connectTimeoutMs: Int = 8_000,
        readTimeoutMs: Int = 15_000,
        followRedirects: Boolean = true,
        insecureLocalTls: Boolean = false,
        onOpen: ((HttpURLConnection) -> Unit)? = null,
        progress: ((Long, Long) -> Unit)? = null,
    ): DirectHttpResponse? = runCatching {
        val parsedUrl = URL(url)
        val conn = (parsedUrl.openConnection() as HttpURLConnection).apply {
            requestMethod = method.uppercase()
            connectTimeout = connectTimeoutMs
            readTimeout = readTimeoutMs
            instanceFollowRedirects = followRedirects
            if (this is HttpsURLConnection && insecureLocalTls && isLoopbackHost(parsedUrl.host)) {
                sslSocketFactory = localLoopbackSslFactory
                hostnameVerifier = HostnameVerifier { h, _ -> isLoopbackHost(h) }
            }
            var hasUa = false
            var hasCt = false
            for ((k, v) in headers) {
                if (k.equals("User-Agent", ignoreCase = true)) hasUa = true
                if (k.equals("Content-Type", ignoreCase = true)) hasCt = true
                if (v.isNotEmpty()) setRequestProperty(k, v)
            }
            if (!hasUa) setRequestProperty("User-Agent", CHROME_UA)
            if (contentType != null && !hasCt) setRequestProperty("Content-Type", contentType)
            if (bodyBytes != null) doOutput = true
        }
        try {
            onOpen?.invoke(conn)
            if (bodyBytes != null) {
                conn.outputStream.use { it.write(bodyBytes) }
            }
            val code = conn.responseCode
            val statusText = conn.responseMessage.orEmpty()
            val stream = if (code in 200..399) conn.inputStream else conn.errorStream
            val data = stream?.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(8192)
                while (true) {
                    val n = input.read(buf)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    progress?.invoke(out.size().toLong(), conn.contentLengthLong)
                }
                out.toByteArray()
            } ?: ByteArray(0)
            val respHeaders = linkedMapOf<String, String>()
            val setCookieLines = mutableListOf<String>()
            conn.headerFields?.forEach { (k, values) ->
                if (k == null || values.isNullOrEmpty()) return@forEach
                if (k.equals("Set-Cookie", ignoreCase = true)) {
                    values.forEach { raw -> if (raw.isNotBlank()) setCookieLines.add(raw) }
                }
                respHeaders[k.lowercase()] = values.joinToString(", ")
            }
            DirectHttpResponse(
                code = code,
                statusText = statusText,
                finalUrl = conn.url?.toString() ?: url,
                bytes = data,
                headers = respHeaders,
                setCookieLines = setCookieLines,
                location = conn.getHeaderField("Location"),
            )
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

    fun mergeCookies(base: String, incoming: String): String {
        val ordered = LinkedHashMap<String, String>()
        for (src in listOf(base, incoming)) {
            for (part in src.split(';')) {
                val trimmed = part.trim()
                val eq = trimmed.indexOf('=')
                if (eq <= 0) continue
                val k = trimmed.substring(0, eq).trim()
                val v = trimmed.substring(eq + 1).trim()
                if (k.isNotEmpty() && v.isNotEmpty()) ordered[k] = v
            }
        }
        return ordered.entries.joinToString("; ") { "${it.key}=${it.value}" }
    }

    fun normalizeHttpsUrl(raw: String?): String? {
        val clean = raw?.trim().orEmpty()
        if (clean.isEmpty()) return null
        return when {
            clean.startsWith("//") -> "https:$clean"
            clean.startsWith("http://", ignoreCase = true) -> {
                val host = clean.substring(7).substringBefore('/')
                val isLocal = host.startsWith("127.0.0.1") ||
                    host.startsWith("10.0.2.2") ||
                    host.startsWith("localhost") ||
                    host.startsWith("192.168.") ||
                    host.startsWith("10.")
                if (isLocal) clean else "https://${clean.substring(7)}"
            }
            else -> clean
        }
    }

    fun formatCnDateFromMs(ms: Long): String {
        if (ms <= 0L) return ""
        val secs = ms / 1000L + 8L * 3600L
        val days = Math.floorDiv(secs, 86_400L)
        val z = days + 719_468L
        val era = (if (z >= 0L) z else z - 146_096L) / 146_097L
        val doe = z - era * 146_097L
        val yoe = (doe - doe / 1460L + doe / 36_524L - doe / 146_096L) / 365L
        val y = yoe + era * 400L
        val doy = doe - (365L * yoe + yoe / 4L - yoe / 100L)
        val mp = (5L * doy + 2L) / 153L
        val d = doy - (153L * mp + 2L) / 5L + 1L
        val m = if (mp < 10L) mp + 3L else mp - 9L
        val year = if (m <= 2L) y + 1L else y
        return "${year}年${m}月${d}日"
    }

    fun sha256Hex(bytes: ByteArray): String =
        bytesToHex(MessageDigest.getInstance("SHA-256").digest(bytes), upper = false)

    fun bytesToHex(bytes: ByteArray, upper: Boolean = false): String {
        val chars = if (upper) "0123456789ABCDEF" else "0123456789abcdef"
        val sb = StringBuilder(bytes.size * 2)
        for (b in bytes) {
            val v = b.toInt() and 0xFF
            sb.append(chars[v ushr 4])
            sb.append(chars[v and 0x0F])
        }
        return sb.toString()
    }
}
