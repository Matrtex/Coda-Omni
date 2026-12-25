// Android 共享多格式歌词解析引擎（LRC / YRC / QRC / KRC / AMLL TTML 逐字、两阶段双轨对齐、二分游标）。

package dev.codaomni.shared

import kotlin.math.abs

object LyricParser {
    private val lrcTimeRegex = Regex("""\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?]""")
    private val yrcLineRegex = Regex("""^\[(\d+),(\d+)](.*)$""")
    private val headerTagRegex = Regex("""^\[[a-zA-Z]+:""")
    private val yrcWordRegex = Regex("""\((\d+),(\d+),\d+\)(.*?)(?=\(\d+,\d+,\d+\)|$)""")
    private val qrcWordRegex = Regex("""([\s\S]*?)\((\d+),(\d+)\)""")
    private val krcWordRegex = Regex("""<(\d+),(\d+),\d+>([^<]*)""")
    private val pTagRegex = Regex("""<p\b([^>]*)>([\s\S]*?)</p>""", RegexOption.IGNORE_CASE)
    private val spanTagRegex = Regex("""<span\b([^>]*)>([\s\S]*?)</span>""", RegexOption.IGNORE_CASE)
    private val htmlTagRegex = Regex("""<[^>]+>""")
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
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return emptyList()
        if (trimmed.contains("<tt") || trimmed.contains("<p ")) {
            val ttml = parseTtml(trimmed)
            if (ttml.isNotEmpty()) return ttml
        }
        if (trimmed.contains("<") && trimmed.contains(">") && trimmed.contains(",")) {
            val krc = parseKrc(trimmed)
            if (krc.isNotEmpty()) return krc
        }
        if (trimmed.contains("](") && trimmed.contains(",")) {
            val yrc = parseYrc(trimmed)
            if (yrc.isNotEmpty()) return yrc
        }
        if (trimmed.contains("(") && trimmed.contains(")") && trimmed.contains(",")) {
            val qrc = parseQrc(trimmed)
            if (qrc.isNotEmpty()) return qrc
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
                val wt = decodeXml(wm.groupValues[3])
                if (wt.isNotEmpty()) {
                    words.add(LyricWordModel(wt, ws, ws + maxOf(wd, 1L)))
                }
            }
            val fullText = normalizeTrimmedWords(words)
            if (fullText.isEmpty()) continue
            val endMs = maxOf(startMs + maxOf(durationMs, 1L), words.last().endMs)
            out.add(LyricLineModel(startMs, endMs, fullText, words = words))
        }
        return out.sortedBy { it.startMs }
    }

    fun parseQrc(qrcText: String): List<LyricLineModel> {
        data class QrcCandidate(val startMs: Long, val durationMs: Long, val words: MutableList<LyricWordModel>, val fallback: String)
        val candidates = mutableListOf<QrcCandidate>()
        var hasQrcToken = false

        for (rawLine in qrcText.lineSequence()) {
            val trimmed = rawLine.trim()
            if (trimmed.isEmpty() || trimmed.startsWith("{") || headerTagRegex.containsMatchIn(trimmed)) continue
            val lm = yrcLineRegex.matchEntire(trimmed) ?: continue
            val startMs = lm.groupValues[1].toLongOrNull() ?: 0L
            val durationMs = lm.groupValues[2].toLongOrNull() ?: 4000L
            val body = lm.groupValues[3]
            val words = mutableListOf<LyricWordModel>()
            for (wm in qrcWordRegex.findAll(body)) {
                hasQrcToken = true
                val wt = decodeXml(wm.groupValues[1])
                val ws = wm.groupValues[2].toLongOrNull() ?: startMs
                val wd = wm.groupValues[3].toLongOrNull() ?: 200L
                if (wt.isNotEmpty()) {
                    words.add(LyricWordModel(wt, ws, ws + maxOf(wd, 1L)))
                }
            }
            val fallback = if (words.isEmpty() && !body.startsWith("(") && !body.startsWith("<")) {
                decodeXml(body).trim()
            } else {
                ""
            }
            candidates.add(QrcCandidate(startMs, durationMs, words, fallback))
        }

        if (!hasQrcToken) return emptyList()
        val out = mutableListOf<LyricLineModel>()
        for (item in candidates) {
            if (item.words.isNotEmpty()) {
                val fullText = normalizeTrimmedWords(item.words)
                if (fullText.isEmpty()) continue
                val endMs = maxOf(item.startMs + maxOf(item.durationMs, 1L), item.words.last().endMs)
                out.add(LyricLineModel(item.startMs, endMs, fullText, words = item.words))
            } else if (item.fallback.isNotEmpty()) {
                out.add(LyricLineModel(item.startMs, item.startMs + maxOf(item.durationMs, 1L), item.fallback))
            }
        }
        return out.sortedBy { it.startMs }
    }

    fun parseKrc(krcText: String): List<LyricLineModel> {
        val out = mutableListOf<LyricLineModel>()
        for (rawLine in krcText.lineSequence()) {
            val trimmed = rawLine.trim()
            if (trimmed.isEmpty()) continue
            val lm = yrcLineRegex.matchEntire(trimmed) ?: continue
            val startMs = lm.groupValues[1].toLongOrNull() ?: 0L
            val durationMs = lm.groupValues[2].toLongOrNull() ?: 4000L
            val body = lm.groupValues[3]
            val words = mutableListOf<LyricWordModel>()
            val firstTagIdx = body.indexOf('<')
            if (firstTagIdx > 0) {
                val lead = decodeXml(body.substring(0, firstTagIdx))
                if (lead.isNotBlank()) {
                    words.add(LyricWordModel(lead, startMs, startMs + 1L))
                }
            }
            for (wm in krcWordRegex.findAll(body)) {
                val off = wm.groupValues[1].toLongOrNull() ?: 0L
                val wd = wm.groupValues[2].toLongOrNull() ?: 200L
                val wt = decodeXml(wm.groupValues[3])
                val ws = startMs + off
                if (words.size == 1 && firstTagIdx > 0 && words[0].endMs == startMs + 1L && ws > startMs) {
                    words[0] = words[0].copy(endMs = ws)
                }
                if (wt.isNotEmpty()) {
                    words.add(LyricWordModel(wt, ws, ws + maxOf(wd, 1L)))
                }
            }
            val fullText = normalizeTrimmedWords(words)
            if (fullText.isEmpty()) continue
            val endMs = maxOf(startMs + maxOf(durationMs, 1L), words.last().endMs)
            out.add(LyricLineModel(startMs, endMs, fullText, words = words))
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
                normalizeTrimmedWords(words)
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
            result.add(LyricLineModel(startMs = startMs, endMs = endMs, text = text))
        }
        return result
    }

    private fun getAttr(attrs: String, name: String): String? {
        val re = Regex("""(?:^|\s)${Regex.escape(name)}\s*=\s*"([^"]*)"""", RegexOption.IGNORE_CASE)
        return re.find(attrs)?.groupValues?.getOrNull(1)?.let { decodeXml(it) }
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
