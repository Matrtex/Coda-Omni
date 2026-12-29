// Android 与 Wear OS 共享领域模型、音频流解析模型、专辑/歌手详情、逐字歌词与评论/听歌报告模型。

package dev.codaomni.shared

import java.util.Calendar
import java.util.Locale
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
    val artistId: String = "",
    val albumId: String = "",
    val previewUrl: String? = null,
    val cid: Long = 0L,
    val extraJson: String? = null,
    val coverReferer: String? = null,
    val pluginFieldsJson: String? = null,
    val likedAt: Long? = null,
    val popularity: Int? = null,
    val artists: List<ArtistItemModel> = emptyList(),
    val kind: String? = null,
) {
    val normalizedKind: String
        get() = when (kind?.trim()?.lowercase(Locale.US)) {
            "cloud" -> "cloud"
            "local" -> "local"
            "song" -> "song"
            else -> if (sourceId.equals("local", ignoreCase = true)) "local" else "song"
        }

    val songKey: String
        get() = if (normalizedKind == "cloud") "cloud:$sourceId:$id" else "$sourceId:$id"
}

data class ResolvedAudioModel(
    val url: String,
    val qualityLabel: String,
    val headers: Map<String, String> = emptyMap(),
    val isTrial: Boolean = false,
    val qualityId: String = "",
    val unavailable: Boolean = false,
    val unavailableReason: String? = null,
    val unavailableMessage: String? = null,
    val sourceName: String = "",
    val mimeType: String? = null,
    val catalog: TrackQualitiesModel? = null,
    val cacheAllowed: Boolean = false,
    val cacheAccountScope: String = "",
    val actualQualityId: String = "",
) {
    /** 手动切换只接受所选档位的完整流，旧插件可省略实际档位。 */
    fun qualitySwitchIssue(target: QualityTierOption): String? = when {
        isTrial -> "仅返回试听片段，音质未切换"
        qualityId.isNotBlank() && qualityId.trim() != target.id -> "返回的档位与所选音质不符，音质未切换"
        else -> null
    }
}

data class PlaylistItemModel(
    val id: String,
    val sourceId: String = "local",
    val sourceName: String = "",
    val shortName: String = "",
    val sourceOrder: Int = 100,
    val name: String,
    val coverUrl: String? = null,
    val copywriter: String = "",
    val trackCount: Int = 0,
    val isPersonalized: Boolean = false,
    val isCloud: Boolean = true,
    val groupName: String = "",
    val isSubscribed: Boolean = false,
    val music: DetailMusicInfo = DetailMusicInfo(),
) {
    val playlistKey: String get() = "$sourceId:$id"

    val resolvedSourceName: String
        get() = sourceName.ifBlank { if (sourceId.equals("local", ignoreCase = true)) "本地" else sourceId }

    val shortSourceName: String
        get() = shortName.ifBlank { resolvedSourceName }

    val resolvedGroupName: String
        get() = groupName.ifBlank { if (isSubscribed) "收藏的歌单" else "创建的歌单" }
}

/** 按平台与平台原生分类（创建/收藏/收藏夹等）归类后的用户歌单分组。 */
data class PlaylistGroupSection(
    val key: String,
    val sourceId: String,
    val sourceName: String,
    val shortSourceName: String,
    val groupName: String,
    val isSubscribed: Boolean,
    val playlists: List<PlaylistItemModel>,
) {
    val sectionTitle: String get() = "$sourceName · $groupName"

    fun chipLabel(multiPlatform: Boolean): String {
        if (!multiPlatform) return groupName
        val compactGroup = when (groupName) {
            "创建的歌单" -> "创建"
            "收藏的歌单" -> "收藏"
            "创建的收藏夹" -> "收藏夹"
            "订阅与收藏夹" -> "订阅"
            else -> groupName
        }
        return "$shortSourceName · $compactGroup"
    }
}

/** 将跨平台用户歌单稳定按「插件顺序 -> 创建优先于收藏 -> 原始分组名」归类，供主页、侧边栏与全屏歌单页共用。 */
fun groupUserPlaylistsByPlatform(playlists: List<PlaylistItemModel>): List<PlaylistGroupSection> {
    if (playlists.isEmpty()) return emptyList()
    val buckets = LinkedHashMap<String, MutableList<PlaylistItemModel>>()
    for (pl in playlists) {
        val sid = pl.sourceId.trim().lowercase(Locale.US).ifEmpty { "local" }
        val gName = pl.resolvedGroupName
        val key = "$sid::${if (pl.isSubscribed) "1" else "0"}::$gName"
        buckets.getOrPut(key) { mutableListOf() }.add(pl)
    }
    return buckets.entries.map { (key, items) ->
        val first = items.first()
        val section = PlaylistGroupSection(
            key = key,
            sourceId = first.sourceId.trim().lowercase(Locale.US).ifEmpty { "local" },
            sourceName = first.resolvedSourceName,
            shortSourceName = first.shortSourceName,
            groupName = first.resolvedGroupName,
            isSubscribed = first.isSubscribed,
            playlists = items,
        )
        first.sourceOrder to section
    }.sortedWith(
        compareBy<Pair<Int, PlaylistGroupSection>>(
            { it.first },
            { it.second.sourceId },
            { if (it.second.isSubscribed) 1 else 0 },
        ),
    ).map { it.second }
}

data class AlbumItemModel(
    val id: String,
    val sourceId: String = "",
    val name: String,
    val artistName: String = "未知歌手",
    val coverUrl: String? = null,
    val publishDate: String = "",
    val trackCount: Int = 0,
    val artistId: String = "",
) {
    val albumKey: String get() = "$sourceId:$id"
}

data class AlbumDetailModel(
    val id: String,
    val sourceId: String,
    val name: String,
    val artistName: String,
    val artistId: String = "",
    val coverUrl: String? = null,
    val publishDate: String = "",
    val company: String = "",
    val description: String = "",
    val tracks: List<SongModel> = emptyList(),
    val music: DetailMusicInfo = DetailMusicInfo(),
)

data class ArtistItemModel(
    val id: String,
    val sourceId: String = "",
    val sourceName: String = "",
    val name: String,
    val avatarUrl: String? = null,
    val musicSize: Int = 0,
    val albumSize: Int = 0,
) {
    val artistKey: String get() = "$sourceId:$id:$name"
}

data class ArtistDetailModel(
    val id: String,
    val sourceId: String,
    val name: String,
    val aliases: List<String> = emptyList(),
    val avatarUrl: String? = null,
    val briefDesc: String = "",
    val musicSize: Int = 0,
    val albumSize: Int = 0,
    val hotSongs: List<SongModel> = emptyList(),
    val albums: List<AlbumItemModel> = emptyList(),
    val music: DetailMusicInfo = DetailMusicInfo(),
)

data class AppUpdateInfoModel(
    val currentVersion: String,
    val latestVersion: String,
    val hasUpdate: Boolean,
    val releaseUrl: String,
    val assetUrl: String,
    val message: String,
)

data class RecommendBundleModel(
    val tracks: List<SongModel> = emptyList(),
    val playlists: List<PlaylistItemModel> = emptyList(),
    val albums: List<AlbumItemModel> = emptyList(),
)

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
    val isBacking: Boolean = false,
    val synced: Boolean = true,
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
    val avatarUrl: String? = null,
    val timeLabel: String = "",
)

data class QualityTierOption(
    val id: String,
    val label: String,
    val tag: String,
    val available: Boolean = true,
    val selectable: Boolean = true,
    val reason: String? = null,
    val bitrateKbps: Int = 0,
    val requiresVip: Boolean = false,
)

data class TrackQualitiesModel(
    val sourceId: String,
    val sourceName: String = "",
    val supportsQualitySwitch: Boolean = true,
    val defaultQuality: String? = null,
    val qualities: List<QualityTierOption> = emptyList(),
) {
    val menuQualities: List<QualityTierOption>
        get() = if (supportsQualitySwitch && qualities.size > 1 && qualities.any { it.available && it.selectable }) qualities else emptyList()

    fun currentLabel(id: String, fallback: String, actualId: String = ""): String {
        if (fallback.startsWith("试听")) return fallback
        val suffix = if (fallback.endsWith(" kbps")) fallback.substringAfterLast(" · ", "") else ""
        fun withSuffix(name: String): String = if (suffix.isBlank()) name else "$name · $suffix"
        val actual = actualId.trim()
        MusicFormatters.knownQualityName(actual)?.let { return withSuffix(it) }
        MusicFormatters.knownQualityName(id)?.let { return withSuffix(it) }
        fun validTierLabel(target: String): String? {
            if (target.isBlank()) return null
            val tier = qualities.firstOrNull { it.id == target }
                ?: qualities.firstOrNull { it.id.equals(target, true) }
                ?: return null
            val label = tier.label.trim()
            if (label.isEmpty()) return null
            if (label.equals(tier.id.trim(), true) && label.all { it.code < 128 }) return null
            val low = label.lowercase(Locale.US)
            if (label.contains("试听") || low.contains("trial") || low.contains("preview")) return null
            return MusicFormatters.knownQualityName(label) ?: label
        }
        validTierLabel(actual)?.let { return withSuffix(it) }
        validTierLabel(id)?.let { return withSuffix(it) }
        return fallback
    }
}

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
    private val qualityNames = buildMap {
        fun names(label: String, vararg ids: String) = ids.forEach { put(it, label) }
        names("标准", "standard", "128k", "low")
        names("较高", "higher", "192k", "medium")
        names("高质量", "aac-256", "aac256", "aac_256")
        names("极高", "exhigh", "high", "320k", "hq")
        names("无损", "alac", "lossless", "sq", "flac")
        names("试听", "trial", "preview")
        names("Hi-Res", "hires", "hr", "hi-res", "hi_res", "flac24bit")
        names("高清臻音", "jyeffect", "effect", "surround")
        names("全景声", "sky", "atmos", "dolby", "spatial", "immersive")
        names("母带", "jymaster", "master")
    }

    fun knownQualityName(id: String): String? =
        qualityNames[id.trim().lowercase(Locale.US)]

    /** 仅转换显示名，插件请求和偏好仍使用原始标识。 */
    fun qualityName(id: String, vararg labels: String?): String {
        val key = id.trim()
        for (raw in labels) {
            val label = raw?.trim().orEmpty()
            if (label.isEmpty() || (label.equals(key, true) && label.all { it.code < 128 })) continue
            return qualityNames[label.lowercase(Locale.US)] ?: label
        }
        return qualityNames[key.lowercase(Locale.US)] ?: key.takeIf { it.any { c -> c.code >= 128 } } ?: "未知音质"
    }

    fun normalizeQuality(quality: String?): String = when (val key = quality?.trim()?.lowercase(Locale.US).orEmpty()) {
        "" -> "lossless"
        "high" -> "exhigh"
        else -> key
    }

    fun formatDuration(ms: Long): String {
        if (ms <= 0L) return "0:00"
        val totalSec = ms / 1000L
        val hours = totalSec / 3600L
        val minutes = (totalSec % 3600L) / 60L
        val seconds = totalSec % 60L
        return if (hours > 0L) {
            "%d:%02d:%02d".format(Locale.US, hours, minutes, seconds)
        } else {
            "%d:%02d".format(Locale.US, minutes, seconds)
        }
    }

    fun formatQualityLabel(quality: String, bitrate: Double? = null): String {
        val baseName = qualityName(quality)
        if (bitrate != null && bitrate > 0.0) {
            val kbps = if (bitrate > 10000.0) bitrate / 1000.0 else bitrate
            val rounded = round(kbps * 10.0) / 10.0
            val text = if (abs(rounded - rounded.toLong()) < 0.01) {
                rounded.toLong().toString()
            } else {
                String.format(Locale.US, "%.1f", rounded)
            }
            return "$baseName · $text kbps"
        }
        return baseName
    }

    /** 紧凑评论数格式化：<=0 返回空串，>999 显示 999+，>=1万 显示 x.x万，>=10万 显示 10万+。 */
    fun formatCommentCountCompact(total: Long): String {
        if (total <= 0L) return ""
        if (total >= 100_000L) return "10万+"
        if (total >= 10_000L) {
            val wan = round((total / 10_000.0) * 10.0) / 10.0
            val numText = if (abs(wan - wan.toLong()) < 0.01) {
                wan.toLong().toString()
            } else {
                String.format(Locale.US, "%.1f", wan)
            }
            return "${numText}万"
        }
        if (total > 999L) return "999+"
        return total.toString()
    }
}
