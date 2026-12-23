// Android 共享多格式歌词解析引擎（LRC / YRC 逐字 / AMLL TTML 逐字、翻译与罗马音对齐、二分定位游标）。

package dev.codaomni.shared

import kotlin.math.abs

object LyricParser {
    private val lrcTimeRegex = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val yrcLineRegex = Regex("""^\[(\d+),(\d+)](.*)$""")
    private val yrcWordRegex = Regex("""\((\d+),(\d+),\d+\)([^(]*)""")
    private val pTagRegex = Regex("""<p\b([^>]*)>([\s\S]*?)</p>""", RegexOption.IGNORE_CASE)
    private val spanTagRegex = Regex("""<span\b([^>]*)>([\s\S]*?)</span>""", RegexOption.IGNORE_CASE)
    private val htmlTagRegex = Regex("""<[^>]+>""")
    private val metaRegex = Regex("""^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|出品|版权|Lyrics|Composed|Arranged)\s*[:：]""", RegexOption.IGNORE_CASE)

    fun parseLrc(
        rawLrc: String,
        translationLrc: String? = null,
        romanizationLrc: String? = null,
        filterMetadata: Boolean = true,
    ): List<LyricLineModel> {
        var lines = parseAutoDetect(rawLrc)
        if (!translationLrc.isNullOrBlank()) {
            val trans = parseRawLrc(translationLrc)
            lines = mergeAux(lines, trans, isTranslation = true)
        }
        if (!romanizationLrc.isNullOrBlank()) {
            val roman = parseRawLrc(romanizationLrc)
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
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return emptyList()
        if (trimmed.contains("<tt") || trimmed.contains("<p ")) {
            val ttml = parseTtml(trimmed)
            if (ttml.isNotEmpty()) return ttml
        }
        if (trimmed.contains("](") && trimmed.contains(",")) {
            val yrc = parseYrc(trimmed)
            if (yrc.isNotEmpty()) return yrc
        }
        return parseRawLrc(trimmed)
    }

    fun parseYrc(yrcText: String): List<LyricLineModel> {
        val out = mutableListOf<LyricLineModel>()
        for (rawLine in yrcText.lineSequence()) {
            val trimmed = rawLine.trim()
            if (trimmed.isEmpty() || trimmed.startsWith("{")) continue
            val lm = yrcLineRegex.matchEntire(trimmed) ?: continue
            val startMs = lm.groupValues[1].toLongOrNull() ?: 0L
            val durationMs = lm.groupValues[2].toLongOrNull() ?: 4000L
            val body = lm.groupValues[3]
            val words = mutableListOf<LyricWordModel>()
            for (wm in yrcWordRegex.findAll(body)) {
                val ws = wm.groupValues[1].toLongOrNull() ?: startMs
                val wd = wm.groupValues[2].toLongOrNull() ?: 200L
                val wt = wm.groupValues[3]
                if (wt.isNotEmpty()) {
                    words.add(LyricWordModel(wt, ws, ws + maxOf(wd, 1L)))
                }
            }
            val fullText = words.joinToString("") { it.text }.trim()
            if (fullText.isEmpty()) continue
            out.add(LyricLineModel(startMs, startMs + maxOf(durationMs, 1L), fullText, words = words))
        }
        return out.sortedBy { it.startMs }
    }

    fun parseTtml(xmlText: String): List<LyricLineModel> {
        val out = mutableListOf<LyricLineModel>()
        for (pm in pTagRegex.findAll(xmlText)) {
            val pAttrs = pm.groupValues[1]
            val pInner = pm.groupValues[2]
            val beginRaw = getAttr(pAttrs, "begin") ?: continue
            val startMs = parseTimestampToMs(beginRaw)
            val endMs = getAttr(pAttrs, "end")?.let { parseTimestampToMs(it) } ?: (startMs + 4000L)
            val isSecondary = (getAttr(pAttrs, "ttm:agent") ?: "").contains("v2")

            val words = mutableListOf<LyricWordModel>()
            var translation: String? = null
            var romanization: String? = null

            for (sm in spanTagRegex.findAll(pInner)) {
                val sAttrs = sm.groupValues[1]
                val content = decodeXml(htmlTagRegex.replace(sm.groupValues[2], ""))
                val role = getAttr(sAttrs, "ttm:role")
                if (role == "x-translation") {
                    val clean = content.trim()
                    if (clean.isNotEmpty()) translation = if (translation == null) clean else "$translation $clean"
                    continue
                }
                if (role == "x-roman") {
                    val clean = content.trim()
                    if (clean.isNotEmpty()) romanization = if (romanization == null) clean else "$romanization $clean"
                    continue
                }
                if (role == "x-bg") continue

                val wb = getAttr(sAttrs, "begin")
                if (wb != null && content.isNotEmpty()) {
                    val ws = parseTimestampToMs(wb)
                    val we = getAttr(sAttrs, "end")?.let { parseTimestampToMs(it) } ?: (ws + 200L)
                    words.add(LyricWordModel(content, ws, maxOf(we, ws + 1L)))
                }
            }

            val plain = if (words.isNotEmpty()) {
                words.joinToString("") { it.text }.trim()
            } else {
                decodeXml(htmlTagRegex.replace(pInner, "")).trim()
            }
            if (plain.isEmpty()) continue
            out.add(
                LyricLineModel(
                    startMs = startMs,
                    endMs = maxOf(endMs, startMs + 100L),
                    text = plain,
                    words = words,
                    translation = translation,
                    romanization = romanization,
                    isSecondaryAgent = isSecondary,
                ),
            )
        }
        return out.sortedBy { it.startMs }
    }

    fun parseTimestampToMs(raw: String): Long {
        val s = raw.trim()
        if (s.endsWith("ms")) return (s.dropLast(2).toDoubleOrNull() ?: 0.0).toLong()
        if (s.endsWith("s")) return ((s.dropLast(1).toDoubleOrNull() ?: 0.0) * 1000.0).toLong()
        val parts = s.split(":")
        return when (parts.size) {
            3 -> {
                val h = parts[0].toDoubleOrNull() ?: 0.0
                val m = parts[1].toDoubleOrNull() ?: 0.0
                val sec = parts[2].toDoubleOrNull() ?: 0.0
                ((h * 3600.0 + m * 60.0 + sec) * 1000.0).toLong()
            }
            2 -> {
                val m = parts[0].toDoubleOrNull() ?: 0.0
                val sec = parts[1].toDoubleOrNull() ?: 0.0
                ((m * 60.0 + sec) * 1000.0).toLong()
            }
            else -> ((s.toDoubleOrNull() ?: 0.0) * 1000.0).toLong()
        }
    }

    private fun mergeAux(lines: List<LyricLineModel>, aux: List<LyricLineModel>, isTranslation: Boolean): List<LyricLineModel> {
        return lines.map { line ->
            val matched = aux
                .filter { abs(it.startMs - line.startMs) <= 350L }
                .minByOrNull { abs(it.startMs - line.startMs) }
            if (matched != null && matched.text.isNotBlank() && matched.text != "//") {
                if (isTranslation) line.copy(translation = matched.text) else line.copy(romanization = matched.text)
            } else {
                line
            }
        }
    }

    private fun parseRawLrc(raw: String): List<LyricLineModel> {
        if (raw.isBlank()) return emptyList()
        val temp = mutableListOf<LyricLineModel>()
        for (line in raw.lineSequence()) {
            val matches = lrcTimeRegex.findAll(line).toList()
            if (matches.isEmpty()) continue
            val text = lrcTimeRegex.replace(line, "").trim()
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

    private fun getAttr(attrs: String, name: String): String? {
        val re = Regex("""(?:^|\s)${Regex.escape(name)}\s*=\s*"([^"]*)"""", RegexOption.IGNORE_CASE)
        return re.find(attrs)?.groupValues?.getOrNull(1)?.let { decodeXml(it) }
    }

    private fun decodeXml(text: String): String = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")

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
