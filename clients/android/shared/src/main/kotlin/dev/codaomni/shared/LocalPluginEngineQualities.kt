// Android 端单曲音质能力目录解析：优先调用插件 getTrackQualities，兜底读取 plugin.json 中的 sources[].profile。

package dev.codaomni.shared

import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

internal fun JSONObject.resolvedQualityId(requested: String): String =
    optCleanString("quality").ifBlank { optCleanString("qualityId", requested) }

internal fun JSONObject.isTrialAudio(): Boolean =
    optBoolean("isTrial", false) || optBoolean("trial", false) || optString("status") == "trial_only"

internal fun parseTrackQualityOption(obj: JSONObject?): QualityTierOption? {
    if (obj == null) return null
    val id = obj.optCleanString("id").ifBlank { obj.optCleanString("quality") }
    if (id.isEmpty()) return null
    val label = obj.optCleanString("label")
        .ifBlank { obj.optCleanString("title") }
        .let { name ->
            val key = name.ifBlank { id }
            val formatted = MusicFormatters.formatQualityLabel(key)
            when {
                formatted != key -> formatted
                key.equals(id, true) && key.matches(Regex("[a-zA-Z0-9_-]+")) -> "未知音质"
                else -> key
            }
        }
    val tag = obj.optCleanString("badge")
        .ifBlank { obj.optCleanString("tag") }
        .ifBlank { obj.optCleanString("detail") }
        .ifBlank {
            val br = obj.optInt("bitrateKbps", 0)
            if (br > 0) "${br}k" else ""
        }
    return QualityTierOption(
        id = id,
        label = label,
        tag = tag,
        available = obj.optBoolean("available", true),
        selectable = obj.optBoolean("selectable", true),
        reason = obj.optCleanStringOrNull("reason"),
    )
}

private fun JSONArray?.parseTiers(): List<QualityTierOption> {
    if (this == null) return emptyList()
    return buildList {
        for (i in 0 until length()) {
            val row = when (val value = opt(i)) {
                is JSONObject -> value
                is String -> JSONObject().put("id", value)
                else -> continue
            }
            parseTrackQualityOption(row)?.let { add(it) }
        }
    }.distinctBy { it.id }
}

internal fun parseTrackQualitiesJson(
    root: JSONObject?,
    fallbackSourceId: String,
    fallbackSourceName: String = "",
    profile: JSONObject? = root?.optJSONObject("profile"),
): TrackQualitiesModel {
    val rows = root?.optJSONArray("qualities").parseTiers()
        .ifEmpty { root?.optJSONArray("items").parseTiers() }
        .ifEmpty { profile?.optJSONArray("qualities").parseTiers() }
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

private fun readPluginProfileJson(rec: InstalledLocalPlugin): JSONObject? {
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
