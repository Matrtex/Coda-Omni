// Android 共享多格式歌词解析引擎（LRC / YRC / QRC / KRC / AMLL TTML 逐字、偏移与单调规整、KRC 内嵌双语、两阶段对齐）。

package dev.codaomni.shared

import org.json.JSONObject
import java.util.Base64
import kotlin.math.abs

object LyricParser {
    private const val MAX_OFFSET_MS = 600_000L
    private const val MAX_KRC_LANGUAGE_LEN = 512 * 1024
    private val lrcTimeRegex = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val offsetTagRegex = Regex("""^\s*\[offset:\s*([+-]?\d+)\s*]\s*$""", setOf(RegexOption.IGNORE_CASE, RegexOption.MULTILINE))
    private val krcLanguageRegex = Regex("""^\s*\[language:([^\]]+)]\s*$""", setOf(RegexOption.IGNORE_CASE, RegexOption.MULTILINE))
    private val qrcXmlAttrRegex = Regex("""LyricContent\s*=\s*(?:"([^"]*)"|'([^']*)')""", RegexOption.IGNORE_CASE)
    private val yrcLineRegex = Regex("""^\[(\d+),(\d+)](.*)$""")
    private val yrcWordRegex = Regex("""\((\d{1,10}),(\d{1,10}),-?\d+\)""")
    private val qrcWordRegex = Regex("""\((\d{1,10}),(\d{1,10})\)""")
    private val krcWordRegex = Regex("""<(\d{1,10}),(\d{1,10}),-?\d+>""")
    private val metaRegex = Regex("""^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|出品|版权|Lyrics|Composed|Arranged)\s*[:：]""", RegexOption.IGNORE_CASE)
    private val multiSpaceRegex = Regex("""[\s\u3000\u00a0]+""")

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
        val source = unwrapQrcXml(trimmed)
        if (source.startsWith("<") && (source.contains("<tt") || source.contains("<p "))) {
            return parseTtml(source)
        }
        if (source.contains(',')) {
            val ranged = parseRanges(source)
            if (ranged.isNotEmpty()) return ranged
        }
        return parseRawLrc(source)
    }

    fun parseYrc(yrcText: String) = parseRanges(yrcText, yrcWordRegex)
    fun parseQrc(qrcText: String) = parseRanges(unwrapQrcXml(qrcText), qrcWordRegex)
    fun parseKrc(krcText: String) = parseRanges(krcText, krcWordRegex)

    internal fun parseOffsetMs(raw: String): Long {
        val m = offsetTagRegex.find(raw) ?: return 0L
        return (m.groupValues[1].toLongOrNull() ?: 0L).coerceIn(-MAX_OFFSET_MS, MAX_OFFSET_MS)
    }

    private fun applyOffsetMs(ms: Long, offsetMs: Long): Long =
        if (offsetMs == 0L) ms.coerceAtLeast(0L) else (ms - offsetMs).coerceAtLeast(0L)

    private fun unwrapQrcXml(raw: String): String {
        if (!raw.contains("LyricContent=")) return raw
        val m = qrcXmlAttrRegex.find(raw) ?: return raw
        val inner = m.groupValues[1].ifEmpty { m.groupValues[2] }
        return decodeXml(inner)
    }

    internal fun isRedundantTranslation(mainText: String, translation: String): Boolean {
        val m = multiSpaceRegex.replace(mainText, " ").trim().lowercase()
        val t = multiSpaceRegex.replace(translation, " ").trim().lowercase()
        return m.isNotEmpty() && m == t
    }

    /** 保持字序不变，修正异常倒挂起始时刻与重叠结束时刻，确保游标单调平滑推进。 */
    internal fun normalizeWordTimeline(words: MutableList<LyricWordModel>) {
        if (words.isEmpty()) return
        val firstStart = words[0].startMs.coerceAtLeast(0L)
        words[0] = words[0].copy(startMs = firstStart, endMs = maxOf(words[0].endMs, firstStart + 1L))
        for (i in 1 until words.size) {
            val prev = words[i - 1]
            val cur = words[i]
            val rawStart = cur.startMs.coerceAtLeast(0L)
            val fixedStart = if (rawStart < prev.startMs) {
                prev.endMs
            } else {
                if (prev.endMs > rawStart && rawStart > prev.startMs) {
                    words[i - 1] = prev.copy(endMs = rawStart)
                }
                rawStart
            }
            words[i] = cur.copy(startMs = fixedStart, endMs = maxOf(cur.endMs, fixedStart + 1L))
        }
    }

    private fun extractKrcLanguageTracks(raw: String): Pair<List<String>, List<String>>? {
        val encoded = krcLanguageRegex.find(raw)?.groupValues?.get(1)?.replace(Regex("""\s+"""), "")
            ?.takeIf { it.isNotEmpty() && it.length <= MAX_KRC_LANGUAGE_LEN } ?: return null
        return runCatching {
            val json = JSONObject(String(Base64.getDecoder().decode(encoded), Charsets.UTF_8))
            val content = json.optJSONArray("content") ?: return null
            val translations = mutableListOf<String>()
            val romanizations = mutableListOf<String>()
            for (i in 0 until content.length()) {
                val entry = content.optJSONObject(i) ?: continue
                val type = entry.optInt("type", -1)
                val rows = entry.optJSONArray("lyricContent") ?: continue
                if (type == 1 && translations.isEmpty()) {
                    for (r in 0 until rows.length()) {
                        val arr = rows.optJSONArray(r)
                        val joined = buildString {
                            if (arr != null) for (c in 0 until arr.length()) append(arr.optString(c, ""))
                        }.trim()
                        translations += if (joined == "//") "" else decodeXml(joined)
                    }
                } else if (type == 0 && romanizations.isEmpty()) {
                    for (r in 0 until rows.length()) {
                        val arr = rows.optJSONArray(r)
                        val parts = buildList {
                            if (arr != null) {
                                for (c in 0 until arr.length()) {
                                    val s = decodeXml(arr.optString(c, "")).trim()
                                    if (s.isNotEmpty()) add(s)
                                }
                            }
                        }
                        val joined = parts.joinToString(" ")
                        romanizations += if (joined == "//") "" else joined
                    }
                }
            }
            if (translations.isEmpty() && romanizations.isEmpty()) null else translations to romanizations
        }.getOrNull()
    }

    // 只把完整的数字标签当作边界，保留正文中的括号、比较符和没有分词的行。
    private fun parseRanges(raw: String, required: Regex? = null): List<LyricLineModel> {
        val offsetMs = parseOffsetMs(raw)
        val krcLang = if (required == null || required == krcWordRegex) extractKrcLanguageTracks(raw) else null
        val result = mutableListOf<LyricLineModel>()
        for (line in raw.lineSequence()) {
            val header = yrcLineRegex.matchEntire(line.trim()) ?: continue
            val rawStart = header.groupValues[1].toLongOrNull() ?: continue
            val duration = header.groupValues[2].toLongOrNull() ?: continue
            if (rawStart !in 0..604_800_000L || duration !in 0..604_800_000L) continue
            val start = applyOffsetMs(rawStart, offsetMs)
            val body = header.groupValues[3]
            val pattern = required ?: listOf(krcWordRegex, yrcWordRegex, qrcWordRegex).firstOrNull {
                it.containsMatchIn(body)
            }
            val tags = pattern?.findAll(body)?.toList().orEmpty()
            val words = mutableListOf<LyricWordModel>()
            var previous = 0
            for ((index, tag) in tags.withIndex()) {
                val rawBegin = tag.groupValues[1].toLong() + if (pattern == krcWordRegex) rawStart else 0L
                val begin = applyOffsetMs(rawBegin, offsetMs)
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
            val text = if (tags.isEmpty()) {
                val decoded = decodeXml(body)
                if (absoluteTag.containsMatchIn(decoded)) {
                    val parsed = enhancedLine(start, start + maxOf(duration, 1L), decoded, offsetMs)
                    words.addAll(parsed.words)
                    parsed.text
                } else {
                    trimInvisiblePadding(decoded)
                }
            } else {
                normalizeTrimmedWords(words)
            }
            if (text.isNotEmpty()) {
                normalizeWordTimeline(words)
                val end = maxOf(start + maxOf(duration, 1L), words.lastOrNull()?.endMs ?: start)
                val idx = result.size
                val embeddedTrans = krcLang?.first?.getOrNull(idx)?.takeIf {
                    it.isNotBlank() && !isRedundantTranslation(text, it)
                }
                val embeddedRoman = krcLang?.second?.getOrNull(idx)?.takeIf { it.isNotBlank() }
                result += LyricLineModel(start, end, text, words, translation = embeddedTrans, romanization = embeddedRoman)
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

    internal fun isInvisiblePaddingChar(ch: Char): Boolean {
        if (ch.isWhitespace()) return true
        if (ch == '\u200B' || ch == '\uFEFF' || ch == '\u3000' || ch == '\u00A0' || ch == '\u180E' || ch == '\u3164') {
            return true
        }
        return when (Character.getType(ch)) {
            Character.FORMAT.toInt(),
            Character.SPACE_SEPARATOR.toInt(),
            Character.LINE_SEPARATOR.toInt(),
            Character.PARAGRAPH_SEPARATOR.toInt(),
            -> true
            else -> false
        }
    }

    internal fun trimInvisiblePadding(text: String): String =
        text.trim(::isInvisiblePaddingChar)

    internal fun normalizeTrimmedWords(words: MutableList<LyricWordModel>): String {
        while (words.isNotEmpty() && trimInvisiblePadding(words.first().text).isEmpty()) words.removeAt(0)
        while (words.isNotEmpty() && trimInvisiblePadding(words.last().text).isEmpty()) words.removeAt(words.lastIndex)
        if (words.isEmpty()) return ""
        words[0] = words[0].copy(text = words[0].text.trimStart(::isInvisiblePaddingChar))
        words[words.lastIndex] = words[words.lastIndex].copy(text = words[words.lastIndex].text.trimEnd(::isInvisiblePaddingChar))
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
            if (result[i].isBacking) return@BooleanArray true
            val existing = if (isTranslation) result[i].translation else result[i].romanization
            !existing.isNullOrEmpty()
        }
        val usedAux = BooleanArray(validAux.size)

        for (j in validAux.indices) {
            val auxItem = validAux[j]
            for (i in result.indices) {
                if (usedMain[i]) continue
                if (result[i].startMs == auxItem.startMs) {
                    if (!isTranslation || !isRedundantTranslation(result[i].text, auxItem.text)) {
                        result[i] = if (isTranslation) result[i].copy(translation = auxItem.text) else result[i].copy(romanization = auxItem.text)
                    }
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
                if (!isTranslation || !isRedundantTranslation(result[bestIdx].text, auxItem.text)) {
                    result[bestIdx] = if (isTranslation) {
                        result[bestIdx].copy(translation = auxItem.text)
                    } else {
                        result[bestIdx].copy(romanization = auxItem.text)
                    }
                }
                usedMain[bestIdx] = true
                usedAux[j] = true
            }
        }
        return result
    }

    private fun parseRawLrc(raw: String): List<LyricLineModel> {
        if (raw.isBlank()) return emptyList()
        val offsetMs = parseOffsetMs(raw)
        val timeline = mutableListOf<Pair<Long, String>>()
        for (line in raw.lineSequence()) {
            val matches = lrcTimeRegex.findAll(line).toList()
            if (matches.isEmpty()) continue
            val text = trimInvisiblePadding(decodeXml(lrcTimeRegex.replace(line, "")))
            for (m in matches) {
                val min = m.groupValues[1].toLong()
                val sec = m.groupValues[2].toLong()
                val frac = m.groupValues[3].ifEmpty { "0" }
                val fracMs = when (frac.length) {
                    1 -> frac.toLong() * 100L
                    2 -> frac.toLong() * 10L
                    else -> frac.take(3).toLong()
                }
                timeline.add(applyOffsetMs(min * 60_000L + sec * 1000L + fracMs, offsetMs) to text)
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
            enhancedLine(startMs, endMs, text, offsetMs).takeIf { it.text.isNotBlank() }?.let(result::add)
        }
        return result
    }

    private val relativeTag = Regex("""<(\d+),(\d+)>""")
    private val absoluteTag = Regex("""<(\d{1,3}:\d{1,2}(?:[.:]\d{1,4})?)>""")

    private fun enhancedLine(start: Long, end: Long, text: String, offsetMs: Long): LyricLineModel {
        val words = mutableListOf<LyricWordModel>()
        var previous = 0
        var time = start
        var matchedTag = false
        fun append(until: Int, from: Long, to: Long) {
            if (until > previous) words += LyricWordModel(text.substring(previous, until), from, maxOf(from + 1, to))
        }
        if (relativeTag.containsMatchIn(text)) {
            for (tag in relativeTag.findAll(text)) {
                val relStart = tag.groupValues[1].toLongOrNull()
                val relDur = tag.groupValues[2].toLongOrNull()
                if (relStart != null && relDur != null) {
                    val begin = start + relStart
                    time = begin + relDur
                    append(tag.range.first, begin, time)
                } else {
                    append(tag.range.first, time, maxOf(time + 1, end))
                }
                previous = tag.range.last + 1
                matchedTag = true
            }
        } else {
            for (tag in absoluteTag.findAll(text)) {
                val parsed = timestamp(tag.groupValues[1])
                if (parsed != null) {
                    val next = maxOf(time, applyOffsetMs(parsed, offsetMs))
                    append(tag.range.first, time, next)
                    time = next
                } else {
                    append(tag.range.first, time, maxOf(time + 1, end))
                }
                previous = tag.range.last + 1
                matchedTag = true
            }
        }
        if (!matchedTag) return LyricLineModel(start, end, text)
        append(text.length, time, maxOf(time + 200, end))
        val plain = normalizeTrimmedWords(words)
        normalizeWordTimeline(words)
        return LyricLineModel(start, words.lastOrNull()?.endMs ?: end, plain, words = words)
    }

    private val hexEntityRegex = Regex("""&#x([0-9a-fA-F]+);""")
    private val decEntityRegex = Regex("""&#(\d+);""")

    private fun decodeXml(text: String): String {
        if ('&' !in text) return text
        var out = text
            .replace("&nbsp;", " ")
            .replace("&apos;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
        out = hexEntityRegex.replace(out) { m ->
            val cp = m.groupValues[1].toIntOrNull(16)
            if (cp != null && cp in 1..0x10FFFF) String(Character.toChars(cp)) else m.value
        }
        out = decEntityRegex.replace(out) { m ->
            val cp = m.groupValues[1].toIntOrNull()
            if (cp != null && cp in 1..0x10FFFF) String(Character.toChars(cp)) else m.value
        }
        return out.replace("&amp;", "&")
    }

    fun findActiveIndex(lines: List<LyricLineModel>, positionMs: Long, offsetMs: Long = 0L): Int =
        findCursor(lines, positionMs, offsetMs).lineIndex

    /** 叠唱时保留主句焦点，伴唱仍按真实时间独立扫光；单独的伴唱行可正常获得焦点（与 Windows lyric_focus 1:1 对齐）。 */
    fun resolveFocusIndex(lines: List<LyricLineModel>, activeIndex: Int, positionMs: Long, offsetMs: Long = 0L): Int {
        if (activeIndex !in lines.indices) return activeIndex
        val cur = lines[activeIndex]
        if (!cur.isBacking) return activeIndex
        val target = positionMs + offsetMs
        for (i in (activeIndex - 1) downTo 0) {
            val candidate = lines[i]
            if (!candidate.isBacking) {
                if (target < candidate.endMs || cur.endMs <= candidate.endMs) {
                    return i
                }
                break
            }
        }
        return activeIndex
    }

    /** 判断某伴唱行在当前播放时刻是否处于活跃演唱区间（用于与主唱叠唱时独立逐字高亮）。 */
    fun isBackingActive(line: LyricLineModel, positionMs: Long, offsetMs: Long = 0L): Boolean {
        if (!line.isBacking || positionMs < 0L) return false
        val target = positionMs + offsetMs
        return target >= line.startMs && target < line.endMs
    }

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
