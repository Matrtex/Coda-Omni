// Android 共享歌单 JSON 安全清洗：拦截 URL userinfo、敏感查询与递归路径/签名/JWT 泄漏并保护大整数标识。
package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.net.URLDecoder
import java.util.Locale

internal object PlaylistSanitize {
    private val SENSITIVE_KEYS = setOf(
        "cookie", "cookies", "setcookie", "authorization", "auth", "authkey", "bearer", "credential",
        "credentials", "password", "passwd", "secret", "session", "sessionid", "sid", "headers",
        "ticket", "token", "accesstoken", "refreshtoken", "idtoken", "authtoken", "csrf", "csrftoken",
        "apikey", "privatekey", "proxypassword", "proxyusername", "proxy", "proxyhost", "proxyport",
        "proxyurl", "url", "audiourl", "streamurl", "playurl", "downloadurl", "previewurl", "proxiedurl",
        "mediaurl", "signedurl", "src", "uri", "audio", "audiodata", "audiobase64", "blob", "bytes",
        "encryption", "localpath", "localuri", "locallrcpath", "filepath", "fullpath", "abspath",
        "realpath", "fspath", "temppath", "cachepath", "lrcpath", "lyricpath", "path", "dir", "folder",
        "directory", "filename", "file", "sig", "sign", "signature", "vkey", "hmac", "mac", "digest",
        "jwt", "policy", "expires", "expire", "wssecret", "wstime", "hdnts", "hdnea", "uin", "guid",
        "referer", "referrer", "coverreferer", "origin", "useragent", "oauth", "nonce", "key",
        "ossaccesskeyid", "qsignature", "qkeytime", "qak", "xamzsignature", "xamzcredential",
        "xamzsecuritytoken", "xamzdate", "xamzexpires", "xgoogsignature", "xgoogcredential",
    )

    private val SENSITIVE_QUERY_KEYS = setOf(
        "sig", "sign", "signature", "vkey", "ticket", "token", "accesstoken", "refreshtoken",
        "idtoken", "authtoken", "auth", "authkey", "key", "apikey", "secret", "cookie", "cookies",
        "setcookie", "session", "sessionid", "sid", "password", "passwd", "credential", "credentials",
        "policy", "expires", "expire", "hmac", "mac", "digest", "jwt", "bearer", "csrf", "csrftoken",
        "ossaccesskeyid", "xamzsignature", "xamzcredential", "xamzsecuritytoken", "xamzdate",
        "xamzexpires", "xgoogsignature", "xgoogcredential", "qsignature", "qkeytime", "qak",
        "wssecret", "wstime", "hdnts", "hdnea", "uin", "guid", "authorization", "proxy", "oauth", "nonce",
    )

    private val JWT_REGEX = Regex("""\beyJ[A-Za-z0-9_-]{4,}\.eyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\b""")
    private val WIN_DRIVE_REGEX = Regex("""^[a-zA-Z]:[\\/]""")
    private val UNIX_ABS_REGEX = Regex(
        """^/(?:Users|home|storage|data|sdcard|var|tmp|etc|mnt|opt|private|Volumes|proc|sys|root|Library|System|Applications)/""",
        RegexOption.IGNORE_CASE,
    )
    private val AUDIO_EXT_REGEX = Regex("""\.(?:mp3|flac|m4a|wav|ogg|aac|wma|m3u8|mpd)(?:$|[?#])""", RegexOption.IGNORE_CASE)

    private fun normToken(key: String): String =
        key.filter { it.isLetterOrDigit() }.lowercase(Locale.US)

    fun isSensitiveKey(key: String): Boolean {
        val norm = normToken(key)
        return norm in SENSITIVE_KEYS ||
            norm.startsWith("xamz") ||
            norm.startsWith("xgoog") ||
            norm.startsWith("qsign") ||
            norm.endsWith("cookie") ||
            norm.endsWith("cookies") ||
            norm.endsWith("password") ||
            norm.endsWith("secret") ||
            norm.endsWith("token") ||
            norm.endsWith("signature") ||
            norm.endsWith("authkey") ||
            norm.endsWith("path") ||
            norm.endsWith("uri")
    }

    private fun isSensitiveQueryKey(key: String): Boolean {
        val norm = normToken(key)
        return norm in SENSITIVE_QUERY_KEYS ||
            norm.startsWith("xamz") ||
            norm.startsWith("xgoog") ||
            norm.startsWith("qsign") ||
            norm.startsWith("oss") ||
            norm.endsWith("cookie") ||
            norm.endsWith("cookies") ||
            norm.endsWith("token") ||
            norm.endsWith("secret") ||
            norm.endsWith("password") ||
            norm.endsWith("signature") ||
            norm.endsWith("authkey")
    }

    private fun safeDecode(raw: String): String =
        runCatching { URLDecoder.decode(raw, "UTF-8") }.getOrDefault(raw)

    private fun hasSensitiveTextMarker(value: String): Boolean {
        val lower = value.lowercase(Locale.US)
        if ("bearer " in lower ||
            "basic " in lower ||
            "ticket=" in lower ||
            "cookie=" in lower ||
            "access_token=" in lower ||
            "refresh_token=" in lower ||
            "authorization=" in lower ||
            "x-amz-signature=" in lower ||
            "x-goog-signature=" in lower ||
            "ossaccesskeyid=" in lower ||
            "wssecret=" in lower ||
            "hdnts=" in lower ||
            "hdnea=" in lower ||
            "vkey=" in lower ||
            "auth_key=" in lower ||
            "/api/proxy/" in lower
        ) return true
        return JWT_REGEX.containsMatchIn(value)
    }

    private fun hasSensitiveParams(raw: String?): Boolean {
        val stripped = raw?.trimStart('?', '#').orEmpty()
        if (stripped.isEmpty()) return false
        for (part in stripped.split('&')) {
            if (part.isEmpty()) continue
            val eq = part.indexOf('=')
            val rk = if (eq >= 0) part.substring(0, eq) else part
            val rv = if (eq >= 0) part.substring(eq + 1) else ""
            if (isSensitiveQueryKey(safeDecode(rk)) || hasSensitiveTextMarker(safeDecode(rv))) return true
        }
        return false
    }

    private fun looksLikeLocalPath(value: String): Boolean {
        val trimmed = value.trim()
        if (trimmed.isEmpty()) return false
        val lower = trimmed.lowercase(Locale.US)
        if (lower.startsWith("file://") ||
            lower.startsWith("content://") ||
            lower.startsWith("blob:") ||
            lower.startsWith("data:audio/") ||
            lower.startsWith("data:application/")
        ) return true
        return WIN_DRIVE_REGEX.containsMatchIn(trimmed) ||
            trimmed.startsWith("\\\\") ||
            trimmed.startsWith("~/") ||
            "../" in trimmed ||
            "..\\" in trimmed ||
            UNIX_ABS_REGEX.containsMatchIn(trimmed)
    }

    fun cleanText(raw: String?, maxLen: Int): String {
        if (raw.isNullOrEmpty()) return ""
        return raw.filter { !it.isISOControl() }.take(maxLen).trim()
    }

    fun sanitizeCoverUrl(raw: String?): String? {
        val trimmed = raw?.trim() ?: return null
        if (trimmed.isEmpty() || trimmed.length > 2048 || '\\' in trimmed || trimmed.any { it.isISOControl() }) {
            return null
        }
        if (!trimmed.startsWith("https://", true) && !trimmed.startsWith("http://", true)) return null
        val schemeIdx = trimmed.indexOf("://")
        val afterScheme = trimmed.substring(schemeIdx + 3)
        val authEnd = afterScheme.indexOfAny(charArrayOf('/', '?', '#'))
        val authority = if (authEnd >= 0) afterScheme.substring(0, authEnd) else afterScheme
        if (authority.isEmpty() || '@' in authority || authority.contains("%40", true)) return null
        val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
        val scheme = uri.scheme?.lowercase(Locale.US)
        if ((scheme != "http" && scheme != "https") || uri.host.isNullOrBlank() || !uri.rawUserInfo.isNullOrEmpty()) {
            return null
        }
        val decodedPath = safeDecode(uri.rawPath.orEmpty())
        val pathLower = decodedPath.lowercase(Locale.US)
        if ("/api/proxy/" in pathLower ||
            ";jsessionid=" in pathLower ||
            ";token=" in pathLower ||
            "/sig/" in pathLower ||
            "/signature/" in pathLower ||
            "/token/" in pathLower ||
            "/ticket/" in pathLower ||
            hasSensitiveTextMarker(decodedPath)
        ) return null
        if (hasSensitiveParams(uri.rawQuery) || hasSensitiveParams(uri.rawFragment) || hasSensitiveTextMarker(trimmed)) {
            return null
        }
        return trimmed
    }

    private fun isSensitiveStringValue(value: String): Boolean {
        val trimmed = value.trim()
        if (trimmed.isEmpty()) return false
        if (looksLikeLocalPath(trimmed) || hasSensitiveTextMarker(trimmed)) return true
        if (trimmed.startsWith("http://", true) || trimmed.startsWith("https://", true)) {
            if (AUDIO_EXT_REGEX.containsMatchIn(trimmed) || sanitizeCoverUrl(trimmed) == null) return true
        }
        return false
    }

    fun sanitizeJsonValue(value: Any?, depth: Int): Any? {
        if (depth > 12 || value == null || value === JSONObject.NULL) return null
        return when (value) {
            is Boolean -> value
            is Number -> value.takeIf { it.toDouble().isFinite() }
            is String -> value.takeIf { it.length <= 4096 && !isSensitiveStringValue(it) }
            is JSONArray -> {
                val out = JSONArray()
                for (i in 0 until value.length()) {
                    sanitizeJsonValue(value.opt(i), depth + 1)?.let { out.put(it) }
                }
                out.takeIf { it.length() > 0 }
            }
            is JSONObject -> sanitizeJsonObject(value, depth + 1).takeIf { it.length() > 0 }
            else -> null
        }
    }

    fun sanitizeJsonObject(obj: JSONObject, depth: Int): JSONObject {
        val out = JSONObject()
        if (depth > 12) return out
        obj.keys().forEach { k ->
            if (!isSensitiveKey(k)) {
                sanitizeJsonValue(obj.opt(k), depth + 1)?.let { out.put(k, it) }
            }
        }
        return out
    }

    /** 仅将超过 JS/64位边界风险的长整数 id/albumId/artistId 预转为字符串，避免 JSONTokener 转成 Double 丢精度。 */
    fun quoteLargeIntegerIdFields(raw: String): String {
        val sb = StringBuilder(raw.length + 32)
        var i = 0
        val len = raw.length
        while (i < len) {
            if (raw[i] != '"') {
                sb.append(raw[i++])
                continue
            }
            val start = i++
            var escaped = false
            while (i < len) {
                val c = raw[i++]
                if (escaped) escaped = false
                else if (c == '\\') escaped = true
                else if (c == '"') break
            }
            val token = raw.substring(start, i)
            sb.append(token)
            val key = if (token.length >= 2) token.substring(1, token.length - 1) else ""
            if (!key.equals("id", true) && !key.equals("albumId", true) && !key.equals("artistId", true)) {
                continue
            }
            var j = i
            while (j < len && raw[j].isWhitespace()) j++
            if (j >= len || raw[j] != ':') continue
            j++
            while (j < len && raw[j].isWhitespace()) j++
            val numStart = j
            if (j < len && raw[j] == '-') j++
            val digitStart = j
            while (j < len && raw[j] in '0'..'9') j++
            val digits = j - digitStart
            if (digits >= 15 && (j >= len || (raw[j] != '.' && raw[j] != 'e' && raw[j] != 'E'))) {
                sb.append(raw, i, numStart)
                sb.append('"')
                sb.append(raw, numStart, j)
                sb.append('"')
                i = j
            }
        }
        return sb.toString()
    }
}
