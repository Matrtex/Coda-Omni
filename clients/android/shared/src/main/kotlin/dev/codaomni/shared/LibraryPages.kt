// 统一处理平台原始游标与喜欢曲目的全量排序，展示切片不参与总数计算。
package dev.codaomni.shared

import org.json.JSONObject
import java.text.Normalizer
import java.time.OffsetDateTime

internal fun JSONObject.nextCursor(offset: Int, rawCount: Int, limit: Int): Int? {
    require(optInt("offset", offset) == offset) { "分页位置不匹配" }
    val total = optInt("total", -1)
    val next = optInt("nextOffset", offset + rawCount)
    val more = when {
        has("hasMore") -> optBoolean("hasMore")
        total >= 0 -> offset + rawCount < total
        !isNull("nextOffset") -> next > offset
        else -> rawCount >= limit
    }
    if (!more) return null
    require(next > offset && rawCount > 0) { "分页游标没有前进" }
    return next
}

internal fun parseLikedTime(value: Any?): Long? {
    val raw = value?.toString()?.trim() ?: return null
    raw.toLongOrNull()?.let {
        return when (it) {
            in 100_000_000L..9_999_999_999L -> it * 1000
            in 100_000_000_000L..9_999_999_999_999L -> it
            else -> null
        }
    }
    return runCatching { OffsetDateTime.parse(raw).toInstant().toEpochMilli() }.getOrNull()
}

enum class LikeSort(val label: String) {
    NEWEST("最近添加"), OLDEST("最早添加"), TITLE("歌名"), ARTIST("歌手"), PLATFORM("平台原序")
}

private fun sortText(text: String): String =
    Normalizer.normalize(text, Normalizer.Form.NFKC).trim().lowercase()

fun sortedLikes(cloud: List<SongModel>, local: List<SongModel>, order: LikeSort): List<SongModel> {
    val rows = (cloud + local).distinctBy { it.songKey }
    if (order == LikeSort.PLATFORM) return rows.groupBy { it.sourceId }.values.flatten()
    if (order == LikeSort.TITLE || order == LikeSort.ARTIST) {
        return rows.map { song ->
            val key = if (order == LikeSort.TITLE) sortText(song.title) else
                sortText(song.artistText).takeUnless { it == "未知歌手" || it == "unknown" }.orEmpty()
            key to song
        }.sortedWith(compareBy({ it.first.isEmpty() }, { it.first })).map { it.second }
    }
    val (known, missing) = rows.partition { it.likedAt != null }
    val newest = order == LikeSort.NEWEST
    val groups = rows.groupBy { it.sourceId }.values.map { group ->
        (if (newest) group else group.reversed()).mapIndexedNotNull { i, song ->
            if (song.likedAt == null) i to song else null
        }
    }
    val timed = if (newest) known.sortedByDescending { it.likedAt } else known.sortedBy { it.likedAt }
    return if (missing.isEmpty()) timed else timed + groups.flatten().sortedBy { it.first }.map { it.second }
}

class LikeList(val all: List<SongModel>) {
    val total get() = all.size
    fun visible(count: Int = 50) = all.take(count)
}
