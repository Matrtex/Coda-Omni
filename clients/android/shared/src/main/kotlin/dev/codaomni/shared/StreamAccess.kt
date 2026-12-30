// 分段请求按已发布的完整清单地址绑定，逐次核验来源、票据及可读取的资源。
package dev.codaomni.shared

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.util.concurrent.ConcurrentHashMap

private val resources = Regex("index\\.m3u8|init\\.mp4|seg/(?:0|[1-9][0-9]{0,3})\\.m4s")
private val remote = ConcurrentHashMap<String, () -> Boolean>()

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
        resource.substringAfter('/').substringBefore('.').toInt() < 4096)
}

// 不复用普通播放的数据源、缓存和请求头。重定向响应即失败，不能把票据带到新地址。
@Throws(IOException::class)
fun openStreamResource(manifest: String, uri: String, position: Long): HttpURLConnection {
    if (!streamResourceAllowed(manifest, uri) || position < 0) throw IOException("分段地址无效或已失效")
    val conn = URL(uri).openConnection(java.net.Proxy.NO_PROXY) as HttpURLConnection
    try {
        conn.instanceFollowRedirects = false
        conn.useCaches = false
        conn.connectTimeout = 10000
        conn.readTimeout = 15000
        conn.setRequestProperty("Accept-Encoding", "identity")
        if (position > 0) conn.setRequestProperty("Range", "bytes=$position-")
        val status = conn.responseCode
        val limit = if (uri == manifest) 512 * 1024L else 64 * 1024 * 1024L
        if (status !in setOf(200, 206) || conn.contentLengthLong !in 1..limit ||
            !streamResourceAllowed(manifest, uri)) throw IOException("分段请求失败")
        return conn
    } catch (e: Exception) {
        conn.disconnect()
        throw IOException("无法读取分段资源")
    }
}
