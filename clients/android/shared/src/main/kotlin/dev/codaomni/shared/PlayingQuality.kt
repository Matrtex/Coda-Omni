// 将音频回执与同源单曲目录合为播放界面的唯一当前档位，扩展行只用于展示。
package dev.codaomni.shared

data class PlayingQuality(val id: String, val label: String, val menu: List<QualityTierOption>)

internal fun List<QualityTierOption>.declaredQuality(id: String): QualityTierOption? =
    firstOrNull { it.id == id } ?: singleOrNull { it.id.equals(id, true) }

internal fun String.displayHint(id: String): String? = trim().takeUnless { label ->
    label.isEmpty() || (label.equals(id, true) && label.all { it.code < 128 })
}

internal fun String.fullTrackLabel() = takeUnless {
    contains("试听") || contains("trial", true) || contains("preview", true)
}

fun TrackQualitiesModel.playingQuality(id: String, fallback: String, actualId: String = ""): PlayingQuality {
    val key = id.trim()
    val actual = actualId.trim()
    val trial = fallback.startsWith("试听")
    val logicalRow = qualities.declaredQuality(key)
    val actualRow = qualities.declaredQuality(actual)
    val receipt = if (fallback.endsWith(" kbps")) fallback.substringBeforeLast(" · ") else fallback
    val actualName = MusicFormatters.knownQualityName(actual)
    val distinct = !trial && actual.isNotEmpty() && (key.isEmpty() || actualRow != null ||
        (actualName != null && actualName != MusicFormatters.knownQualityName(key) && actualName != logicalRow?.label))
    val row = if (distinct) actualRow else logicalRow
    val selected = row?.id ?: if (distinct) actual else key
    val label = when {
        trial -> fallback
        else -> row?.takeIf { it.hasDeclaredLabel }?.label?.displayHint(selected)?.fullTrackLabel()
            ?: (if (distinct && !key.equals(actual, true)) actualName else null)
            ?: receipt.displayHint(selected)?.fullTrackLabel()
            ?: MusicFormatters.qualityName(selected)
    }
    val menu = menuQualities
    val rows = when {
        menu.isEmpty() || selected.isEmpty() -> menu
        row != null -> qualities.map { if (it.id == selected) it.copy(label = label) else it }
        else -> listOf(QualityTierOption(selected, label, "", selectable = false, reason = "当前播放")) + qualities
    }
    return PlayingQuality(selected, label, rows)
}
