// Android 与 Wear OS 共享领域模型、逐字歌词与评论/听歌报告模型。

package dev.codaomni.shared

import java.util.Calendar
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

data class LyricWordModel(
    val text: String,
    val startMs: Long,
    val endMs: Long,
)

data class LyricLineModel(
    val startMs: Long,
    val endMs: Long,
    val text: String,
    val words: List<LyricWordModel> = emptyList(),
    val translation: String? = null,
    val romanization: String? = null,
    val isSecondaryAgent: Boolean = false,
)

data class LyricCursorModel(
    val lineIndex: Int,
    val wordIndex: Int,
    val wordProgress: Float,
)

data class CommentItemModel(
    val id: String,
    val nickname: String,
    val content: String,
    val likedCount: Int = 0,
)

data class PluginSummaryModel(
    val id: String,
    val name: String,
    val version: String,
    val mode: String,
    val active: Boolean,
)

data class ListeningRecordModel(
    val song: SongModel,
    val playedAtMs: Long,
    val listenedMs: Long,
)

data class ListeningReportModel(
    val totalPlays: Int,
    val totalMinutes: Long,
    val uniqueSongs: Int,
    val topArtist: String,
    val peakHour: Int,
) {
    companion object {
        fun build(records: List<ListeningRecordModel>): ListeningReportModel {
            val totalPlays = records.size
            val totalMs = records.sumOf { it.listenedMs.coerceAtLeast(0L) }
            val uniqueSongs = records.map { it.song.songKey }.toSet().size
            val artistCounts = mutableMapOf<String, Int>()
            val hourCounts = mutableMapOf<Int, Int>()
            val cal = Calendar.getInstance()
            for (rec in records) {
                artistCounts[rec.song.artistText] = (artistCounts[rec.song.artistText] ?: 0) + 1
                cal.timeInMillis = rec.playedAtMs
                val hour = cal.get(Calendar.HOUR_OF_DAY)
                hourCounts[hour] = (hourCounts[hour] ?: 0) + 1
            }
            val topArtist = artistCounts.maxByOrNull { it.value }?.key ?: "暂无"
            val peakHour = hourCounts.maxByOrNull { it.value }?.key ?: 21
            return ListeningReportModel(
                totalPlays = totalPlays,
                totalMinutes = totalMs / 60_000L,
                uniqueSongs = uniqueSongs,
                topArtist = topArtist,
                peakHour = peakHour,
            )
        }
    }
}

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
