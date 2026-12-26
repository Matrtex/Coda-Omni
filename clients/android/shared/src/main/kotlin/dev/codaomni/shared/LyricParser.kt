// Android 共享多格式歌词解析引擎（LRC / YRC / QRC / KRC / AMLL TTML 逐字、两阶段双轨对齐、二分游标）。

package dev.codaomni.shared

import kotlin.math.abs

object LyricParser {
    private val lrcTimeRegex = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val yrcLineRegex = Regex("""^\[(\d+),(\d+)](.*)$""")
    private val yrcWordRegex = Regex("""\((\d{1,10}),(\d{1,10}),-?\d+\)""")
    private val qrcWordRegex = Regex("""\((\d{1,10}),(\d{1,10})\)""")
    private val krcWordRegex = Regex("""<(\d{1,10}),(\d{1,10}),-?\d+>""")
    private val metaRegex = Regex("""^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|出品|版权|Lyrics|Composed|Arranged)\s*[:：]""", RegexOption.IGNORE_CASE)

    fun parseLrc(
        rawLrc: String,
        translationLrc: String? = null,
        romanizationLrc: String? = null,
        filterMetadata: Boolean = false,
    ): List<LyricLineModel> {
        var lines = parseAutoDetect(rawLrc)
        if (!translationLrc.isNullOrBlank()) {
            val trans = parseAutoDetect(translationLrc)
            lines = mergeAux(lines, trans, isTranslation = true)
        }
        if (!romanizationLrc.isNullOrBlank()) {
            val roman = parseAutoDetect(romanizationLrc)
            lines = mergeAux(lines, roman, isTranslation = false)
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

    fun parseAutoDetect(raw: String): List<LyricLineModel> {
        val trimmed = raw.trim().removePrefix("\uFEFF")
        if (trimmed.isEmpty()) return emptyList()
        if (trimmed.startsWith("<") && (trimmed.contains("<tt") || trimmed.contains("<p "))) {
            return parseTtml(trimmed)
        }
        if (trimmed.contains(',')) {
            val ranged = parseRanges(trimmed)
            if (ranged.isNotEmpty()) return ranged
        }
        return parseRawLrc(trimmed)
    }

    fun parseYrc(yrcText: String) = parseRanges(yrcText, yrcWordRegex)
    fun parseQrc(qrcText: String) = parseRanges(qrcText, qrcWordRegex)
    fun parseKrc(krcText: String) = parseRanges(krcText, krcWordRegex)

    // 只把完整的数字标签当作边界，保留正文中的括号、比较符和没有分词的行。
    private fun parseRanges(raw: String, required: Regex? = null): List<LyricLineModel> {
        val result = mutableListOf<LyricLineModel>()
        for (line in raw.lineSequence()) {
            val header = yrcLineRegex.matchEntire(line.trim()) ?: continue
            val start = header.groupValues[1].toLongOrNull() ?: continue
            val duration = header.groupValues[2].toLongOrNull() ?: continue
            if (start !in 0..604_800_000L || duration !in 0..604_800_000L) continue
            val body = header.groupValues[3]
            val pattern = required ?: listOf(krcWordRegex, yrcWordRegex, qrcWordRegex).firstOrNull {
                it.containsMatchIn(body)
            }
            val tags = pattern?.findAll(body)?.toList().orEmpty()
            val words = mutableListOf<LyricWordModel>()
            var previous = 0
            for ((index, tag) in tags.withIndex()) {
                val begin = tag.groupValues[1].toLong() + if (pattern == krcWordRegex) start else 0L
                val until = begin + tag.groupValues[2].toLong().coerceAtLeast(1L)
                val after = tag.range.last + 1
                val text = if (pattern == qrcWordRegex) {
                    body.substring(previous, tag.range.first)
                } else {
                    if (index == 0 && tag.range.first > 0) {
                        val lead = decodeXml(body.substring(0, tag.range.first))
                        if (lead.isNotBlank()) words += LyricWordModel(lead, start, maxOf(start + 1, begin))
                    }
                    body.substring(after, tags.getOrNull(index + 1)?.range?.first ?: body.length)
                }
                if (text.isNotEmpty()) words += LyricWordModel(decodeXml(text), begin, until)
                previous = after
            }
            if (pattern == qrcWordRegex && previous < body.length && words.isNotEmpty()) {
                words[words.lastIndex] = words.last().copy(text = words.last().text + decodeXml(body.substring(previous)))
            }
            val text = if (tags.isEmpty()) decodeXml(body).trim() else normalizeTrimmedWords(words)
            if (text.isNotEmpty()) {
                val end = maxOf(start + maxOf(duration, 1L), words.lastOrNull()?.endMs ?: start)
                result += LyricLineModel(start, end, text, words)
            }
        }
        if (required != null && result.none { it.words.isNotEmpty() }) return emptyList()
        return result.sortedBy { it.startMs }
    }

    fun parseTtml(xmlText: String): List<LyricLineModel> = parseTimedXml(xmlText)

    fun parseTimestampToMs(raw: String): Long = timestamp(raw) ?: 0L

    internal fun timestamp(raw: String): Long? {
        val text = raw.trim()
        val ms = if (text.endsWith("ms")) {
            text.dropLast(2).toDoubleOrNull() ?: return null
        } else {
            val parts = text.removeSuffix("s").split(':')
            if (parts.size !in 1..3) return null
            parts.fold(0.0) { time, part -> time * 60 + (part.toDoubleOrNull() ?: return null) } * 1000
        }
        return ms.takeIf { it in 0.0..604_800_000.0 }?.let { Math.round(it) }
    }

    private fun normalizeTrimmedWords(words: MutableList<LyricWordModel>): String {
        while (words.isNotEmpty() && words.first().text.isBlank()) words.removeAt(0)
        while (words.isNotEmpty() && words.last().text.isBlank()) words.removeAt(words.lastIndex)
        if (words.isEmpty()) return ""
        words[0] = words[0].copy(text = words[0].text.trimStart())
        words[words.lastIndex] = words[words.lastIndex].copy(text = words[words.lastIndex].text.trimEnd())
        return words.joinToString("") { it.text }
    }

    private fun mergeAux(
        lines: List<LyricLineModel>,
        aux: List<LyricLineModel>,
        isTranslation: Boolean,
        toleranceMs: Long = 500L,
    ): List<LyricLineModel> {
        if (lines.isEmpty() || aux.isEmpty()) return lines
        val validAux = aux.filter { it.text.isNotBlank() && it.text.trim() != "//" }.sortedBy { it.startMs }
        if (validAux.isEmpty()) return lines

        val result = lines.toMutableList()
        val usedMain = BooleanArray(result.size) { i ->
            val existing = if (isTranslation) result[i].translation else result[i].romanization
            !existing.isNullOrEmpty()
        }
        val usedAux = BooleanArray(validAux.size)

        for (j in validAux.indices) {
            val auxItem = validAux[j]
            for (i in result.indices) {
                if (usedMain[i]) continue
                if (result[i].startMs == auxItem.startMs) {
                    result[i] = if (isTranslation) result[i].copy(translation = auxItem.text) else result[i].copy(romanization = auxItem.text)
                    usedMain[i] = true
                    usedAux[j] = true
                    break
                }
                if (result[i].startMs > auxItem.startMs) break
            }
        }

        for (j in validAux.indices) {
            if (usedAux[j]) continue
            val auxItem = validAux[j]
            var prevBound = Long.MIN_VALUE
            for (p in j - 1 downTo 0) {
                if (validAux[p].startMs < auxItem.startMs) {
                    prevBound = validAux[p].startMs + 1L
                    break
                }
            }
            var nextBound = Long.MAX_VALUE
            for (n in j + 1 until validAux.size) {
                if (validAux[n].startMs > auxItem.startMs) {
                    nextBound = validAux[n].startMs - 1L
                    break
                }
            }
            val lo = maxOf(prevBound, auxItem.startMs - toleranceMs)
            val hi = minOf(nextBound, auxItem.startMs + toleranceMs)
            if (lo > hi) continue

            var bestIdx = -1
            var bestDiff = toleranceMs + 1L
            for (i in result.indices) {
                if (usedMain[i]) continue
                val ms = result[i].startMs
                if (ms < lo) continue
                if (ms > hi) break
                val diff = abs(ms - auxItem.startMs)
                if (diff < bestDiff) {
                    bestDiff = diff
                    bestIdx = i
                }
            }
            if (bestIdx >= 0) {
                result[bestIdx] = if (isTranslation) {
                    result[bestIdx].copy(translation = auxItem.text)
                } else {
                    result[bestIdx].copy(romanization = auxItem.text)
                }
                usedMain[bestIdx] = true
                usedAux[j] = true
            }
        }
        return result
    }

    private fun parseRawLrc(raw: String): List<LyricLineModel> {
        if (raw.isBlank()) return emptyList()
        val timeline = mutableListOf<Pair<Long, String>>()
        for (line in raw.lineSequence()) {
            val matches = lrcTimeRegex.findAll(line).toList()
            if (matches.isEmpty()) continue
            val text = decodeXml(lrcTimeRegex.replace(line, "")).trim()
            for (m in matches) {
                val min = m.groupValues[1].toLong()
                val sec = m.groupValues[2].toLong()
                val frac = m.groupValues[3].ifEmpty { "0" }
                val fracMs = when (frac.length) {
                    1 -> frac.toLong() * 100L
                    2 -> frac.toLong() * 10L
                    else -> frac.take(3).toLong()
                }
                timeline.add((min * 60_000L + sec * 1000L + fracMs) to text)
            }
        }
        timeline.sortBy { it.first }
        val result = mutableListOf<LyricLineModel>()
        for (idx in timeline.indices) {
            val (startMs, text) = timeline[idx]
            if (text.isEmpty()) continue
            var endMs = startMs + 5000L
            for (j in idx + 1 until timeline.size) {
                if (timeline[j].first > startMs) {
                    endMs = maxOf(startMs + 200L, timeline[j].first)
                    break
                }
            }
            enhancedLine(startMs, endMs, text).takeIf { it.text.isNotBlank() }?.let(result::add)
        }
        return result
    }

    private val relativeTag = Regex("""<(\d+),(\d+)>""")
    private val absoluteTag = Regex("""<(\d{1,3}:\d{1,2}(?:\.\d{1,3})?)>""")

    private fun enhancedLine(start: Long, end: Long, text: String): LyricLineModel {
        val words = mutableListOf<LyricWordModel>()
        var previous = 0
        var time = start
        fun append(until: Int, from: Long, to: Long) {
            if (until > previous) words += LyricWordModel(text.substring(previous, until), from, maxOf(from + 1, to))
        }
        if (relativeTag.containsMatchIn(text)) {
            for (tag in relativeTag.findAll(text)) {
                val begin = start + (tag.groupValues[1].toLongOrNull() ?: continue)
                time = begin + (tag.groupValues[2].toLongOrNull() ?: continue)
                append(tag.range.first, begin, time)
                previous = tag.range.last + 1
            }
        } else {
            for (tag in absoluteTag.findAll(text)) {
                val next = timestamp(tag.groupValues[1]) ?: continue
                if (next < time) continue
                append(tag.range.first, time, next)
                previous = tag.range.last + 1
                time = next
            }
        }
        if (previous == 0) return LyricLineModel(start, end, text)
        append(text.length, time, maxOf(time + 200, end))
        val plain = normalizeTrimmedWords(words)
        return LyricLineModel(start, words.lastOrNull()?.endMs ?: end, plain, words = words)
    }

    private fun decodeXml(text: String): String = text
        .replace("&nbsp;", " ")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")

    fun findActiveIndex(lines: List<LyricLineModel>, positionMs: Long, offsetMs: Long = 0L): Int =
        findCursor(lines, positionMs, offsetMs).lineIndex

    fun findCursor(lines: List<LyricLineModel>, positionMs: Long, offsetMs: Long = 0L): LyricCursorModel {
        if (lines.isEmpty()) return LyricCursorModel(-1, -1, 0f)
        val target = positionMs + offsetMs
        if (target < lines[0].startMs) return LyricCursorModel(-1, -1, 0f)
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
        val line = lines[ans]
        if (line.words.isEmpty()) {
            val rawSpan = maxOf(300L, line.endMs - line.startMs)
            val charLen = line.text.length.coerceAtLeast(1)
            val estimatedVocalSpan = (charLen * 340L).coerceIn(1200L, 6200L)
            val effectiveSpan = minOf(rawSpan, estimatedVocalSpan).toFloat()
            return LyricCursorModel(ans, -1, ((target - line.startMs) / effectiveSpan).coerceIn(0f, 1f))
        }
        var wordIdx = -1
        var progress = 0f
        for ((i, w) in line.words.withIndex()) {
            if (target >= w.startMs) {
                wordIdx = i
                val wd = maxOf(1L, w.endMs - w.startMs).toFloat()
                progress = ((target - w.startMs) / wd).coerceIn(0f, 1f)
            } else {
                break
            }
        }
        return LyricCursorModel(ans, wordIdx, progress)
    }
}
