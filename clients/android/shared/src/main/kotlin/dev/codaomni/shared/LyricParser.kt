// Android 共享 LRC 歌词解析、双语翻译对齐与二分时间游标查找器。

package dev.codaomni.shared

import kotlin.math.abs

object LyricParser {
    private val timeRegex = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val metaRegex = Regex("""^\s*(作词|作曲|编曲|制作人|混音|母带|出品|版权|Lyrics|Composed)\s*[:：]""", RegexOption.IGNORE_CASE)

    fun parseLrc(rawLrc: String, translationLrc: String? = null, filterMetadata: Boolean = true): List<LyricLineModel> {
        var lines = parseRaw(rawLrc)
        if (!translationLrc.isNullOrBlank()) {
            val trans = parseRaw(translationLrc)
            lines = lines.map { line ->
                val matched = trans
                    .filter { abs(it.startMs - line.startMs) <= 350L }
                    .minByOrNull { abs(it.startMs - line.startMs) }
                if (matched != null && matched.text.isNotBlank() && matched.text != "//") {
                    line.copy(translation = matched.text)
                } else {
                    line
                }
            }
        }
        if (filterMetadata && lines.size > 3) {
            var start = 0
            while (start < minOf(lines.size - 1, 8) && metaRegex.containsMatchIn(lines[start].text)) {
                start++
            }
            lines = lines.drop(start)
        }
        return lines
    }

    private fun parseRaw(raw: String): List<LyricLineModel> {
        if (raw.isBlank()) return emptyList()
        val temp = mutableListOf<LyricLineModel>()
        for (line in raw.lineSequence()) {
            val matches = timeRegex.findAll(line).toList()
            if (matches.isEmpty()) continue
            val text = timeRegex.replace(line, "").trim()
            if (text.isEmpty()) continue
            for (m in matches) {
                val min = m.groupValues[1].toLong()
                val sec = m.groupValues[2].toLong()
                val frac = m.groupValues[3].ifEmpty { "0" }
                val fracMs = when (frac.length) {
                    1 -> frac.toLong() * 100L
                    2 -> frac.toLong() * 10L
                    else -> frac.take(3).toLong()
                }
                val startMs = min * 60_000L + sec * 1000L + fracMs
                temp.add(LyricLineModel(startMs = startMs, endMs = startMs + 4000L, text = text))
            }
        }
        temp.sortBy { it.startMs }
        return temp.mapIndexed { idx, item ->
            val endMs = if (idx + 1 < temp.size) maxOf(item.startMs + 200L, temp[idx + 1].startMs) else item.startMs + 5000L
            item.copy(endMs = endMs)
        }
    }

    fun findActiveIndex(lines: List<LyricLineModel>, positionMs: Long, offsetMs: Long = 0L): Int {
        if (lines.isEmpty()) return -1
        val target = positionMs + offsetMs
        if (target < lines[0].startMs) return -1
        var lo = 0
        var hi = lines.lastIndex
        var ans = 0
        while (lo <= hi) {
            val mid = (lo + hi) ushr 1
            if (lines[mid].startMs <= target) {
                ans = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        return ans
    }
}
