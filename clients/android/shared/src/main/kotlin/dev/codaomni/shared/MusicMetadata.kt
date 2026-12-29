// 从插件的音乐元数据白名单提取流派、标签与发行年，排除 ID、链接及其他无关字段。
package dev.codaomni.shared

import java.time.Instant
import java.time.ZoneOffset
import org.json.JSONArray
import org.json.JSONObject

// 只随详情页传递，不能把推断结果写回歌曲或影响歌单序列化。
data class DetailMusicInfo(
    val tags: List<String> = emptyList(),
    val subtitle: String = "",
    val trackTags: List<String> = emptyList(),
    val releaseYears: List<Int> = emptyList(),
    val genres: List<String> = emptyList(),
    val trackGenres: Map<String, List<String>> = emptyMap(),
)

internal fun JSONObject.summaryMusicInfo() = DetailMusicInfo(
    tags = musicTags(),
    subtitle = optCleanString("subtitle"),
)

internal fun JSONObject.musicLabels(vararg keys: String): List<String> = buildList {
    fun collect(value: Any?) {
        val name = when (value) {
            is String -> value
            is JSONObject -> value.opt("name") as? String
            else -> null
        }?.trim()?.take(96)
        if (!name.isNullOrEmpty() && name != "null") add(name)
    }
    for (key in keys) {
        val raw = opt(key)
        if (raw is JSONArray) {
            for (i in 0 until minOf(raw.length(), 16)) collect(raw.opt(i))
        } else {
            collect(raw)
        }
    }
}

internal fun JSONObject.genres() = musicLabels("genre", "genres", "style", "styles", "theme", "themes")

internal fun JSONObject.musicTags() = musicLabels("genre", "genres", "tags", "tag", "style", "styles", "mood")

private val YEAR = Regex("""(?<!\d)(?:19|20)\d{2}(?!\d)""")

fun musicReleaseYear(date: String): Int? {
    val raw = date.trim()
    YEAR.find(raw)?.let { return it.value.toInt() }
    if (raw.length == 8 && raw.all(Char::isDigit)) {
        YEAR.matchEntire(raw.take(4))?.let { return it.value.toInt() }
    }
    val timestamp = raw.toLongOrNull() ?: return null
    val time = when (raw.removePrefix("-").length) {
        in 8..10 -> Instant.ofEpochSecond(timestamp)
        in 11..13 -> Instant.ofEpochMilli(timestamp)
        else -> return null
    }
    return time.atZone(ZoneOffset.UTC).year.takeIf { it in 1900..2099 }
}

internal fun JSONObject.musicYear(): Int? {
    for (key in listOf("year", "releaseYear", "publishDate", "releaseDate", "publishTime", "releaseTime")) {
        val value = opt(key)
        if (value !is String && value !is Number) continue
        musicReleaseYear(value.toString())?.let { return it }
    }
    return null
}
