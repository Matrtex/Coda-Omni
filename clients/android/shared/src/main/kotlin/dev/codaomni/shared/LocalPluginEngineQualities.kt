// Android 端单曲音质能力目录解析：优先调用插件 getTrackQualities，兜底读取 plugin.json 中的 sources[].profile。

package dev.codaomni.shared

import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

internal fun JSONObject.resolvedQualityId(requested: String): String =
    optCleanString("quality").ifBlank { optCleanString("qualityId", requested) }

// 不从请求档位或成功播放推断缓存许可，旧插件未明确声明时只允许在线播放。
internal fun JSONObject.permitsAudioCache(): Boolean {
    val flags = listOf("cacheAllowed", "allowCache", "cacheable").filter { has(it) }
    return flags.isNotEmpty() && flags.all { opt(it) == true } &&
        resolvedQualityId("").isNotBlank() && !isTrialAudio() &&
        !optBoolean("drm") && !optBoolean("preview") && !optBoolean("unavailable")
}

internal fun JSONObject.isTrialAudio(): Boolean =
    optBoolean("isTrial", false) || optBoolean("trial", false) || optBoolean("isPreview", false) ||
        optString("status") == "trial_only" || optString("reason") == "trial_only"

internal fun parseTrackQualityOption(obj: JSONObject?, source: QualityTierOption? = null): QualityTierOption? {
    if (obj == null) return null
    val id = obj.optCleanString("id").ifBlank { obj.optCleanString("quality") }
    if (id.isEmpty()) return null
    val declared = obj.optCleanString("label").displayHint(id)
        ?: obj.optCleanString("title").displayHint(id)
        ?: source?.takeIf { it.hasDeclaredLabel }?.label
    val bitrate = obj.optInt("bitrateKbps", source?.bitrateKbps ?: 0)
    val tag = obj.optCleanString("badge")
        .ifBlank { obj.optCleanString("tag") }
        .ifBlank { obj.optCleanString("detail") }
        .ifBlank {
            if (bitrate > 0) "${bitrate}k" else source?.tag.orEmpty()
        }
    val available = obj.optBoolean("available", true)
    val selectable = obj.optBoolean("selectable", true)
    val rawReason = obj.optCleanStringOrNull("reason")
    val reason = rawReason ?: if (!available || !selectable) "暂不可用" else null
    return QualityTierOption(
        id = id,
        label = declared ?: MusicFormatters.qualityName(id),
        hasDeclaredLabel = declared != null,
        tag = tag,
        available = available,
        selectable = selectable,
        reason = reason,
        bitrateKbps = bitrate,
        requiresVip = obj.optBoolean("requiresVip", source?.requiresVip ?: false),
    )
}

private fun JSONArray?.parseTiers(source: Map<String, QualityTierOption> = emptyMap()): List<QualityTierOption> {
    if (this == null) return emptyList()
    return buildList {
        for (i in 0 until length()) {
            val row = when (val value = opt(i)) {
                is JSONObject -> value
                is String -> JSONObject().put("id", value)
                else -> continue
            }
            val id = row.optCleanString("id").ifEmpty { row.optCleanString("quality") }
            parseTrackQualityOption(row, source[id] ?: source.values.singleOrNull { it.id.equals(id, true) })?.let { add(it) }
        }
    }.distinctBy { it.id }
}

internal fun parseTrackQualitiesJson(
    root: JSONObject?,
    fallbackSourceId: String,
    fallbackSourceName: String = "",
    profile: JSONObject? = root?.optJSONObject("profile"),
): TrackQualitiesModel {
    val profileTiers = profile?.optJSONArray("qualities").parseTiers()
    val source = profileTiers.associateBy { it.id }
    val dynamicRows = root?.optJSONArray("qualities").parseTiers(source)
        .ifEmpty { root?.optJSONArray("items").parseTiers(source) }
        .ifEmpty { root?.optJSONArray("availableQualities").parseTiers(source) }
    val rows = if (dynamicRows.isEmpty()) {
        profileTiers
    } else {
        val head = mutableListOf<QualityTierOption>()
        val tail = mutableListOf<QualityTierOption>()
        profileTiers.forEachIndexed { idx, tier ->
            if (!tier.available && !tier.selectable && dynamicRows.none { it.id.equals(tier.id, ignoreCase = true) }) {
                val disabled = tier.copy(available = false, selectable = false, reason = tier.reason?.takeIf { it.isNotBlank() } ?: "暂不可用")
                if (idx == 0) head.add(disabled) else tail.add(disabled)
            }
        }
        head + dynamicRows + tail
    }
    val declared = root?.optCleanStringOrNull("defaultQuality") ?: profile?.optCleanStringOrNull("defaultQuality")
    val enabled = profile?.optBoolean("supportsQualitySwitch", true) ?: true
    return TrackQualitiesModel(
        sourceId = root?.optCleanString("sourceId", fallbackSourceId) ?: fallbackSourceId,
        sourceName = root?.optCleanString("sourceName", fallbackSourceName) ?: fallbackSourceName,
        supportsQualitySwitch = root?.optBoolean("supportsQualitySwitch", enabled) ?: enabled,
        defaultQuality = rows.firstOrNull { it.id == declared && it.available && it.selectable }?.id
            ?: rows.firstOrNull { it.available && it.selectable }?.id,
        qualities = rows,
    )
}

internal fun readPluginProfileJson(rec: InstalledLocalPlugin): JSONObject? {
    val file = File(rec.dirPath, "plugin.json")
    if (!file.isFile) return null
    val manifest = runCatching { JSONObject(file.readText(Charsets.UTF_8)) }.getOrNull() ?: return null
    val sources = manifest.optJSONArray("sources") ?: return null
    for (i in 0 until sources.length()) {
        val src = sources.optJSONObject(i) ?: continue
        if (src.optCleanString("id").equals(rec.sourceId, true)) return src.optJSONObject("profile")
    }
    return null
}

suspend fun LocalPluginEngine.getTrackQualities(song: SongModel): TrackQualitiesModel {
    val (rec, host) = findHostForSource(song.sourceId) ?: return TrackQualitiesModel(sourceId = song.sourceId)
    val profile = readPluginProfileJson(rec)
    val raw = if (host.hasCapability(rec.sourceId, "playback.audio@1")) {
        withTimeoutOrNull(4_000L) {
            runCatching {
                host.invoke(rec.sourceId, "playback.audio@1", "getTrackQualities", JSONArray().put(songToPluginJson(song)))
            }.getOrNull()
        }
    } else {
        null
    }
    val response = when (raw) {
        is JSONArray -> JSONObject().put("qualities", raw)
        is JSONObject -> raw
        else -> null
    }
    return parseTrackQualitiesJson(response, rec.sourceId, rec.name, profile)
}

internal fun readSourceQualities(rec: InstalledLocalPlugin): List<QualityTierOption> =
    readPluginProfileJson(rec)?.optJSONArray("qualities").parseTiers()
/** 码率档位从高到低，特效档保留声明位置；选中特效时仍保留全部普通档。 */
internal fun TrackQualitiesModel.playbackTiers(preferred: String, vip: Boolean): List<String> {
    if (qualities.isEmpty()) {
        val first = preferred.ifBlank { "lossless" }
        return buildList {
            add(first)
            if (MusicFormatters.isAboveLossless(first)) add("lossless")
            if (first != "standard") add("standard")
        }
    }
    val rows = qualities.filter { it.available && (!it.requiresVip || vip) && (!supportsQualitySwitch || it.selectable) }
    if (!supportsQualitySwitch) return rows.take(1).map { it.id }
    val rated = rows.filter { it.bitrateKbps > 0 }.sortedByDescending { it.bitrateKbps }.iterator()
    val ordered = rows.map { if (it.bitrateKbps > 0) rated.next() else it }
    val selected = ordered.firstOrNull { it.id == preferred } ?: return ordered.map { it.id }
    return if (selected.bitrateKbps == 0) (listOf(selected) + (ordered - selected)).map { it.id }
    else ordered.dropWhile { it != selected }.map { it.id }
}
