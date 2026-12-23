// Android 端单曲音质能力目录解析：优先调用插件 getTrackQualities，兜底读取 plugin.json 中的 sources[].profile。

package dev.codaomni.shared

import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

internal fun parseTrackQualityOption(obj: JSONObject?): QualityTierOption? {
    if (obj == null) return null
    val id = obj.optCleanString("id").ifBlank { obj.optCleanString("quality") }
    if (id.isEmpty()) return null
    val label = obj.optCleanString("label")
        .ifBlank { obj.optCleanString("title") }
        .ifBlank { MusicFormatters.formatQualityLabel(id) }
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

internal fun parseTrackQualitiesJson(
    root: JSONObject?,
    fallbackSourceId: String,
    fallbackSourceName: String = "",
): TrackQualitiesModel {
    if (root == null) {
        return TrackQualitiesModel(sourceId = fallbackSourceId, sourceName = fallbackSourceName)
    }
    val arr = root.optJSONArray("qualities")
    val list = buildList {
        if (arr != null) {
            for (i in 0 until arr.length()) {
                parseTrackQualityOption(arr.optJSONObject(i))?.let { add(it) }
            }
        }
    }
    val sourceId = root.optCleanString("sourceId", fallbackSourceId)
    val sourceName = root.optCleanString("sourceName", fallbackSourceName)
    val defaultQuality = root.optCleanStringOrNull("defaultQuality")
    val supportsSwitch = root.optBoolean("supportsQualitySwitch", list.count { it.available && it.selectable } > 1)
    return TrackQualitiesModel(
        sourceId = sourceId,
        sourceName = sourceName,
        supportsQualitySwitch = supportsSwitch,
        defaultQuality = defaultQuality,
        qualities = list,
    )
}

private fun readPluginProfileJson(rec: InstalledLocalPlugin): JSONObject? {
    val file = File(rec.dirPath, "plugin.json")
    if (!file.isFile) return null
    val manifest = runCatching { JSONObject(file.readText(Charsets.UTF_8)) }.getOrNull() ?: return null
    val sources = manifest.optJSONArray("sources") ?: return null
    for (i in 0 until sources.length()) {
        val src = sources.optJSONObject(i) ?: continue
        val sid = src.optCleanString("id")
        if (sid.equals(rec.sourceId, true) || i == 0) {
            val profile = src.optJSONObject("profile")
            if (profile != null) return profile
        }
    }
    return null
}

suspend fun LocalPluginEngine.getTrackQualities(song: SongModel): TrackQualitiesModel {
    val pair = findHostForSource(song.sourceId)
        ?: return TrackQualitiesModel(sourceId = song.sourceId)
    val (rec, host) = pair
    val profile = readPluginProfileJson(rec)
    val pluginRes = if (host.hasCapability(rec.sourceId, "playback.audio@1")) {
        withTimeoutOrNull(4_000L) {
            runCatching {
                host.invoke(rec.sourceId, "playback.audio@1", "getTrackQualities", JSONArray().put(songToPluginJson(song)))
            }.getOrNull()
        }
    } else {
        null
    }
    val dynamicQualities = when (pluginRes) {
        is JSONArray -> buildList {
            for (i in 0 until pluginRes.length()) {
                parseTrackQualityOption(pluginRes.optJSONObject(i))?.let { add(it) }
            }
        }
        is JSONObject -> {
            val arr = pluginRes.optJSONArray("qualities") ?: pluginRes.optJSONArray("items")
            buildList {
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        parseTrackQualityOption(arr.optJSONObject(i))?.let { add(it) }
                    }
                }
            }
        }
        else -> emptyList()
    }
    val finalQualities = if (dynamicQualities.isNotEmpty()) {
        dynamicQualities
    } else {
        val arr = profile?.optJSONArray("qualities")
        buildList {
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    parseTrackQualityOption(arr.optJSONObject(i))?.let { add(it) }
                }
            }
        }
    }
    val defaultQuality = profile?.optCleanStringOrNull("defaultQuality") ?: finalQualities.firstOrNull { it.available }?.id
    val supportsSwitch = profile?.optBoolean("supportsQualitySwitch", finalQualities.count { it.available && it.selectable } > 1)
        ?: (finalQualities.count { it.available && it.selectable } > 1)
    return TrackQualitiesModel(
        sourceId = rec.sourceId,
        sourceName = rec.name,
        supportsQualitySwitch = supportsSwitch,
        defaultQuality = defaultQuality,
        qualities = finalQualities,
    )
}
