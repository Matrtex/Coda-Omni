// 插件授权页专用会话，限制来源、一次性回调、有效期和目标插件。

package dev.codaomni.shared

import java.net.URI
import java.net.URLDecoder
import java.security.SecureRandom
import java.util.concurrent.TimeUnit

class PluginWebAuthorization private constructor(
    val platform: PlatformAccountModel,
    val origin: String,
) {
    private val state = ByteArray(16).apply { SecureRandom().nextBytes(this) }.joinToString("") { "%02x".format(it) }
    private val startedAt = System.nanoTime()
    private var closed = false
    val launchUrl = "${platform.webLoginAuthorizeUrl}#state=$state&client=native"

    internal fun matches(bridge: BridgeApiClient, sourceId: String): Boolean =
        sourceId == platform.sourceId && platform.authorizationBridgeUrl == bridge.baseUrl.takeIf { bridge.remoteBridgeOnline }

    sealed interface Result {
        class Authorized(val credential: String) : Result
        data object Cancelled : Result
        data object Invalid : Result
    }

    fun close() {
        closed = true
    }

    fun finish(currentPage: String?, callback: String): Result = finishAt(currentPage, callback, System.nanoTime())

    internal fun finishAt(currentPage: String?, callback: String, now: Long): Result {
        if (closed) return Result.Invalid
        closed = true
        if (now - startedAt >= TimeUnit.MILLISECONDS.toNanos(TIMEOUT_MS) ||
            originOf(currentPage) != origin || !callback.startsWith(CALLBACK) || callback.length > 25_000
        ) return Result.Invalid

        // 只解析 URLSearchParams 形式的片段，拒绝重复字段、额外字段和畸形转义。
        val pairs = callback.removePrefix(CALLBACK).split('&', limit = 3)
        if (pairs.size != 2) return Result.Invalid
        val fields = mutableMapOf<String, String>()
        for (pair in pairs) {
            val name = pair.substringBefore('=')
            if (name !in setOf("state", "credential", "error") || fields.containsKey(name)) return Result.Invalid
            val raw = pair.substringAfter('=', "")
            if (raw.isEmpty() || !FORM_VALUE.matches(raw)) return Result.Invalid
            fields[name] = runCatching { URLDecoder.decode(raw, "UTF-8") }.getOrNull() ?: return Result.Invalid
        }
        if (fields["state"] != state) return Result.Invalid
        if (fields["error"] == "cancelled") return Result.Cancelled
        val credential = fields["credential"] ?: return Result.Invalid
        if (credential.isBlank() || credential != credential.trim() || credential.any { it.isISOControl() || it == '\uFFFD' } ||
            credential.toByteArray(Charsets.UTF_8).size > 8192
        ) return Result.Invalid
        return Result.Authorized(credential)
    }

    companion object {
        const val TIMEOUT_MS = 300_000L
        private const val CALLBACK = "codaomni-auth://complete#"
        private val FORM_VALUE = Regex("[a-zA-Z0-9*_.%+~-]+")

        fun open(bridge: BridgeApiClient, platform: PlatformAccountModel): PluginWebAuthorization? {
            val url = platform.webLoginAuthorizeUrl ?: return null
            if (!platform.enabled || !platform.supported || '#' in url || url.toByteArray().size > 4096) return null
            val origin = originOf(url) ?: return null
            if (platform.authorizationBridgeUrl != bridge.baseUrl.takeIf { bridge.remoteBridgeOnline }) return null
            return PluginWebAuthorization(platform, origin)
        }

        fun originOf(url: String?): String? {
            if (url.isNullOrEmpty() || url.length > 8192) return null
            val uri = runCatching { URI(url) }.getOrNull() ?: return null
            if (!uri.scheme.equals("https", true) || uri.rawUserInfo != null || uri.host.isNullOrEmpty()) return null
            if (uri.port != -1 && uri.port !in 1..65535) return null
            val host = uri.host.lowercase()
            val authority = host + if (uri.port == -1) "" else ":${uri.port}"
            if (!uri.rawAuthority.equals(authority, true)) return null
            return "https://" + if (uri.port == 443) host else authority
        }
    }
}
