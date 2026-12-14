// Android 与 Wear OS 共享领域模型、统一音质格式化与听歌报告数据结构。

package dev.codaomni.shared

import kotlin.math.abs
import kotlin.math.round

data class SongModel(
    val id: String,
    val sourceId: String = "local",
    val title: String,
    val artistText: String = "未知歌手",
    val albumName: String = "",
    val durationMs: Long = 0L,
    val coverUrl: String? = null,
    val localUri: String? = null,
) {
    val songKey: String get() = "$sourceId:$id"
}

data class LyricLineModel(
    val startMs: Long,
    val endMs: Long,
    val text: String,
    val translation: String? = null,
)

data class PluginSummaryModel(
    val id: String,
    val name: String,
    val version: String,
    val mode: String,
    val active: Boolean,
)

enum class LoopMode {
    REPEAT_ALL,
    SHUFFLE,
    REPEAT_ONE,
    SEQUENCE,
}

object MusicFormatters {
    private val qualityNames = mapOf(
        "standard" to "标准",
        "higher" to "较高",
        "exhigh" to "极高",
        "lossless" to "无损",
        "hires" to "Hi-Res",
        "jyeffect" to "高清臻音",
        "sky" to "全景声",
        "jymaster" to "母带",
    )

    fun formatDuration(ms: Long): String {
        if (ms <= 0L) return "0:00"
        val totalSec = ms / 1000L
        val hours = totalSec / 3600L
        val minutes = (totalSec % 3600L) / 60L
        val seconds = totalSec % 60L
        return if (hours > 0L) {
            "%d:%02d:%02d".format(hours, minutes, seconds)
        } else {
            "%d:%02d".format(minutes, seconds)
        }
    }

    fun formatQualityLabel(quality: String, bitrate: Double? = null): String {
        val baseName = qualityNames[quality.lowercase()] ?: quality
        if (bitrate != null && bitrate > 0.0) {
            val kbps = if (bitrate > 10000.0) bitrate / 1000.0 else bitrate
            val rounded = round(kbps * 10.0) / 10.0
            val text = if (abs(rounded - rounded.toLong()) < 0.01) {
                rounded.toLong().toString()
            } else {
                "%.1f".format(rounded)
            }
            return "$baseName · $text kbps"
        }
        return baseName
    }
}
