// 分段请求按已发布的完整清单地址绑定，逐次核验来源、票据及统一错误分类。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URI
import java.net.URL
import java.util.concurrent.ConcurrentHashMap

private val resources = Regex("index\\.m3u8|init\\.mp4|seg/(?:0|[1-9][0-9]{0,3})\\.m4s")
private val remote = ConcurrentHashMap<String, () -> Boolean>()

// 异常链不挂载原始网络/文件系统异常，避免本机票据、回环端口或远端地址进入日志与堆栈。
class StreamResourceException(
    val stage: PlaybackStage,
    val reason: PlaybackReason,
    message: String,
    val retryable: Boolean = false,
    val deltaFrames: Long? = null,
) : IOException(message)

internal fun remoteManifest(endpoint: String, path: String): String? {
    if (!streamTicket.matches(path)) return null
    val base = runCatching { URI(endpoint) }.getOrNull() ?: return null
    if (base.scheme !in setOf("http", "https") || base.host.isNullOrEmpty() || base.rawUserInfo != null ||
        base.rawQuery != null || base.rawFragment != null || base.port !in -1..65535 || base.port == 0 ||
        base.normalize() != base || '%' in base.rawPath) return null
    return endpoint + path
}

internal fun registerRemoteManifest(url: String, current: () -> Boolean): Boolean {
    remote.entries.removeIf { !it.value() }
    return current() && remote.size < 64 && remote.putIfAbsent(url, current) == null
}

internal fun forgetRemoteManifest(url: String) = remote.remove(url) != null

fun isStreamRoute(url: String): Boolean =
    runCatching { URI(url).path?.contains("/api/proxy/stream/") == true }.getOrDefault(false)

fun streamResourceAllowed(manifest: String, uri: String): Boolean {
    if (!localStreamRegistered(manifest) && remote[manifest]?.invoke() != true) return false
    val base = manifest.substringBeforeLast('/') + "/"
    if (!uri.startsWith(base)) return false
    val resource = uri.removePrefix(base)
    return resources.matches(resource) && (!resource.startsWith("seg/") ||
        resource.substringAfter('/').substringBefore('.').toInt() < MAX_SEGMENTS)
}

// 不复用普通播放的数据源、缓存和请求头。重定向响应即失败，不能把票据带到新地址。
@Throws(IOException::class)
fun openStreamResource(
    manifest: String,
    uri: String,
    position: Long,
    method: String = "GET",
): HttpURLConnection {
    if (!streamResourceAllowed(manifest, uri) || position < 0 ||
        method !in setOf("GET", "HEAD") || (method == "HEAD" && position != 0L)) {
        throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Rejected, "分段地址无效或已失效", retryable = false)
    }
    val conn = URL(uri).openConnection(java.net.Proxy.NO_PROXY) as HttpURLConnection
    try {
        conn.requestMethod = method
        conn.instanceFollowRedirects = false
        conn.useCaches = false
        conn.connectTimeout = 10000
        conn.readTimeout = 15000
        conn.setRequestProperty("Accept-Encoding", "identity")
        if (method == "GET" && position > 0) conn.setRequestProperty("Range", "bytes=$position-")
        val status = conn.responseCode
        if (status !in setOf(200, 206)) {
            val (stage, reason) = classifyHttpStatus(status, conn.getHeaderField(SEGMENT_ERROR_HEADER))
            // 确定性 502（含 clock/timeout/fetch）及 4xx/3xx 不盲重试；仅 408/504 网关超时属瞬态错误。
            val retryable = status == 408 || status == 504
            throw StreamResourceException(stage, reason, "分段请求失败", retryable = retryable)
        }
        val limit = if (uri == manifest) 512 * 1024L else 64 * 1024 * 1024L
        if (conn.contentLengthLong !in 1..limit) {
            val (stage, reason) = when {
                uri.endsWith("/init.mp4") -> PlaybackStage.Init to PlaybackReason.InvalidLength
                uri == manifest -> PlaybackStage.Init to PlaybackReason.InvalidManifest
                else -> PlaybackStage.Fetch to PlaybackReason.InvalidLength
            }
            throw StreamResourceException(stage, reason, "分段长度无效", retryable = false)
        }
        if (!streamResourceAllowed(manifest, uri)) {
            throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Rejected, "分段地址已失效", retryable = false)
        }
        return conn
    } catch (e: CancellationException) {
        conn.disconnect()
        throw e
    } catch (e: StreamResourceException) {
        conn.disconnect()
        throw e
    } catch (_: SocketTimeoutException) {
        conn.disconnect()
        throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Timeout, "分段请求超时", retryable = true)
    } catch (_: Exception) {
        conn.disconnect()
        throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Request, "无法读取分段资源", retryable = true)
    }
}

@Throws(IOException::class)
fun readStreamManifest(manifest: String): String {
    val conn = openStreamResource(manifest, manifest, 0L, method = "GET")
    try {
        val expected = conn.contentLengthLong
        val buffer = ByteArray(8192)
        val out = ByteArrayOutputStream(expected.toInt().coerceAtLeast(256))
        var remaining = expected
        val input = conn.inputStream
        while (remaining > 0L) {
            val n = try {
                input.read(buffer, 0, minOf(buffer.size.toLong(), remaining).toInt())
            } catch (_: SocketTimeoutException) {
                throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Timeout, "清单读取超时", retryable = true)
            } catch (_: IOException) {
                throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "清单读取中断", retryable = true)
            }
            if (n < 0) {
                throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "清单读取不完整", retryable = true)
            }
            if (n > 0) {
                out.write(buffer, 0, n)
                remaining -= n.toLong()
            }
        }
        return out.toString(Charsets.UTF_8.name())
    } finally {
        conn.disconnect()
    }
}

@Throws(IOException::class)
fun probeStreamSegment(manifest: String, index: Int) {
    if (index !in 0 until MAX_SEGMENTS) {
        throw StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Rejected, "分片下标无效", retryable = false)
    }
    val uri = manifest.substringBeforeLast('/') + "/seg/$index.m4s"
    val conn = openStreamResource(manifest, uri, 0L, method = "HEAD")
    conn.disconnect()
}
