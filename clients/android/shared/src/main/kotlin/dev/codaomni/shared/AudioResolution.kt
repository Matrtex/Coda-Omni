// 本机沙盒和远程桥接共用的音频响应、试听时长及结构化错误解析。
package dev.codaomni.shared

import org.json.JSONObject

private val failureLabels = mapOf(
    "source_not_installed" to "音源未安装或已停用",
    "vip_required" to "该曲目需要平台会员权限",
    "copyright_restricted" to "该曲目暂无版权或已下架",
    "region_locked" to "当前地区不可播放",
    "drm_protected" to "该音频受 DRM 保护",
    "login_required" to "请先登录对应平台",
    "quality_unsupported" to "当前曲目不支持所选音质",
    "network_error" to "音频加载超时或网络异常",
    "unavailable" to "当前曲目暂不可播放",
)

internal fun audioFailure(
    source: String,
    code: String = "",
    message: String = "",
    loggedIn: Boolean = false,
): ResolvedAudioModel {
    val text = "$code $message".lowercase()
    fun contains(vararg words: String) = words.any { it in text }
    val reason = when {
        code in failureLabels && code != "unavailable" -> code
        contains("source_not_installed", "未安装") -> "source_not_installed"
        contains("drm") -> "drm_protected"
        contains("vip", "会员") -> "vip_required"
        contains("region", "地区", "geo_block") -> "region_locked"
        contains("copyright", "版权", "下架") -> "copyright_restricted"
        contains("login", "登录", "unauthorized", "401") -> "login_required"
        contains("quality", "音质") -> "quality_unsupported"
        contains("network", "timeout", "timed out", "网络", "超时", "连接") -> "network_error"
        else -> "unavailable"
    }
    val label = if (reason == "login_required" && loggedIn) "当前账号暂无该曲目播放权限"
    else failureLabels.getValue(reason)
    return ResolvedAudioModel("", "暂不可播", unavailable = true, unavailableReason = reason,
        unavailableMessage = "$source · $label", sourceName = source)
}

internal fun parseAudioResponse(
    root: JSONObject,
    sourceId: String,
    sourceName: String,
    requested: String,
    loggedIn: Boolean,
    bridgeUrl: String? = null,
    status: Int = 200,
    catalog: TrackQualitiesModel? = null,
): ResolvedAudioModel {
    val audio = root.optJSONObject("audio") ?: root
    val proxied = audio.optCleanString("proxiedUrl")
    val segmented = audio.opt("format") == "fmp4-hls"
    val url = when {
        segmented && bridgeUrl != null -> remoteManifest(bridgeUrl, audio.opt("proxiedUrl") as? String ?: "")
            ?: return audioFailure(sourceName)
        segmented -> (audio.opt("url") as? String)?.takeIf { localStreamRegistered(it, sourceId) }
            ?: return audioFailure(sourceName)
        bridgeUrl != null && proxied.startsWith("/") -> bridgeUrl + proxied
        bridgeUrl != null && proxied.startsWith("http") -> proxied
        else -> audio.optCleanString("url")
    }
    if (listOf(root, audio).any { !it.optCleanString("sourceId", sourceId).equals(sourceId, true) }) {
        return audioFailure(sourceName)
    }
    if (status !in 200..299 || url.isBlank() || audio.optBoolean("unavailable") || root.optString("status") == "unavailable") {
        val code = root.optCleanString("reason").ifBlank { root.optCleanString("code") }
            .ifBlank { if (status >= 500) "network_error" else "" }
        return audioFailure(sourceName, code, root.optCleanString("message", root.optCleanString("error")), loggedIn)
    }
    if (!segmented && isStreamRoute(url)) return audioFailure(sourceName)
    val headers = if (segmented) emptyMap() else buildMap {
        for (obj in listOf(root, audio)) {
            val h = obj.optJSONObject("headers") ?: continue
            for (key in h.keys()) h.optCleanStringOrNull(key)?.let { put(key, it) }
        }
    }
    val trial = root.isTrialAudio() || audio.isTrialAudio()
    val ms = sequenceOf(audio, root).flatMap {
        sequenceOf(it.optLong("trialDurationMs"), it.optLong("previewDurationMs"), it.optLong("trialSeconds") * 1000)
    }.firstOrNull { it >= 1000 } ?: audio.optLong("durationMs").takeIf { trial && it in 1000..90_000 }
    val returned = audio.resolvedQualityId(requested)
    val actualQuality = audio.optCleanString("actualQuality").ifBlank { audio.optCleanString("actual_quality") }
    val bitrate = audio.optDouble("bitrate", audio.optDouble("bitrateKbps", 0.0))
    val tiers = if (root.has("availableQualities") || root.has("qualities") || root.has("profile")) {
        parseTrackQualitiesJson(root, sourceId, sourceName)
    } else catalog
    val quality = tiers?.qualities?.declaredQuality(returned)?.id ?: returned
    val hint = (audio.optCleanString("qualityLabel").displayHint(quality)
        ?: root.optCleanString("qualityLabel").displayHint(quality))?.fullTrackLabel()
    val formatted = MusicFormatters.formatQualityLabel(quality, bitrate, hint)
    val label = when {
        trial && ms != null -> "试听 · ${ms / 1000}s"
        trial -> "试听"
        else -> (tiers ?: TrackQualitiesModel(sourceId)).currentLabel(quality, formatted, actualQuality)
    }
    return ResolvedAudioModel(url, label, headers, trial, quality, sourceName = sourceName,
        mimeType = if (audio.optString("format") == "fmp4-hls") "application/x-mpegURL"
            else audio.optCleanStringOrNull("mimeType"), catalog = tiers,
        cacheAllowed = audio.optString("format") != "fmp4-hls" && audio.permitsAudioCache() && !trial &&
            listOf("cacheAllowed", "allowCache", "cacheable").none { root.opt(it) == false },
        cacheAccountScope = audio.optCleanString("cacheAccountScope").ifBlank { root.optCleanString("cacheAccountScope") },
        actualQualityId = actualQuality,
    )
}
