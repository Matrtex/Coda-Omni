// 按层级解析 TTML，将显式 x-bg 和声拆分为独立伴唱行（保留真实逐字时间、不混入主句、无异常空行），支持 dur 与缺省段首回退。
package dev.codaomni.shared

import org.xml.sax.Attributes
import org.xml.sax.InputSource
import org.xml.sax.helpers.DefaultHandler
import java.io.StringReader
import javax.xml.parsers.SAXParserFactory

internal fun parseTimedXml(xml: String): List<LyricLineModel> {
    if (xml.contains("<!DOCTYPE", true) || xml.contains("<!ENTITY", true)) return emptyList()
    val handler = TimedXmlHandler()
    return runCatching {
        val input = xml.replace("&nbsp;", "&#160;")
        // Android 与 JVM 的命名空间默认值不同，部分插件省略了 ttm 前缀声明。
        val factory = SAXParserFactory.newInstance().apply { isNamespaceAware = false }
        factory.newSAXParser().parse(InputSource(StringReader(input)), handler)
        handler.lines.sortedWith(compareBy<LyricLineModel>({ it.startMs }, { if (it.isBacking) 1 else 0 }))
    }.getOrDefault(emptyList())
}

private class XmlLineDraft(
    var start: Long?,
    var explicitEnd: Long?,
    var dur: Long?,
    val secondary: Boolean,
    val backing: Boolean,
) {
    val text = StringBuilder()
    val translation = StringBuilder()
    val roman = StringBuilder()
    val words = mutableListOf<LyricWordModel>()
    var openWord: LyricWordModel? = null
    var previous = 0

    fun startWord(begin: Long, end: Long) {
        finishWord(begin)
        openWord = LyricWordModel("", begin, end)
    }

    fun finishWord(next: Long) {
        val word = openWord ?: return
        openWord = null
        val part = text.substring(previous)
        if (part.isNotEmpty()) {
            val until = if (word.endMs < 0L) next else word.endMs
            words += word.copy(text = part, endMs = maxOf(word.startMs + 1L, until))
        }
        previous = text.length
    }

    fun build(fallbackStart: Long? = null, fallbackEnd: Long? = null): LyricLineModel? {
        val firstWordStart = words.firstOrNull()?.startMs ?: openWord?.startMs
        val begin = start ?: firstWordStart ?: fallbackStart ?: return null
        val lastWordEnd = openWord?.endMs?.takeIf { it > begin } ?: words.lastOrNull()?.endMs?.takeIf { it > begin }
        val resolvedEnd = explicitEnd
            ?: dur?.let { begin + it }
            ?: lastWordEnd
            ?: fallbackEnd
            ?: (begin + 4000L)
        finishWord(resolvedEnd)
        val plain = if (words.isNotEmpty()) {
            LyricParser.normalizeTrimmedWords(words)
        } else {
            LyricParser.trimInvisiblePadding(text.toString())
        }
        if (plain.isEmpty()) return null
        if (words.isNotEmpty()) {
            LyricParser.normalizeWordTimeline(words)
        }
        val finalEnd = maxOf(resolvedEnd, words.lastOrNull()?.endMs ?: begin, begin + 1L)
        val rawTrans = LyricParser.trimInvisiblePadding(translation.toString())
        val finalTrans = rawTrans.takeIf {
            !backing && it.isNotEmpty() && it != "//" && !LyricParser.isRedundantTranslation(plain, it)
        }
        val finalRoman = LyricParser.trimInvisiblePadding(roman.toString()).takeIf {
            !backing && it.isNotEmpty() && it != "//"
        }
        return LyricLineModel(
            startMs = begin,
            endMs = finalEnd,
            text = plain,
            words = words.toList(),
            translation = finalTrans,
            romanization = finalRoman,
            isSecondaryAgent = secondary,
            isBacking = backing,
        )
    }
}

private class TimedXmlHandler : DefaultHandler() {
    val lines = mutableListOf<LyricLineModel>()
    private val roles = mutableListOf<Pair<String, Boolean>>()
    private var current: XmlLineDraft? = null
    private var savedMain: XmlLineDraft? = null

    override fun startElement(uri: String?, localName: String?, qName: String, attrs: Attributes) {
        val parentRole = roles.lastOrNull()?.first.orEmpty()
        val rawRole = attrs.getValue("ttm:role") ?: attrs.getValue("role")
        val local = qName.substringAfter(':')
        fun time(key: String) = attrs.getValue(key)?.takeIf { it.isNotBlank() }?.let(LyricParser::timestamp)

        var nextRole = if (parentRole == "x-translation" || parentRole == "x-roman" || parentRole == "x-romanization") {
            parentRole
        } else {
            when (rawRole) {
                "x-bg", "x-translation", "x-roman", "x-romanization" -> rawRole
                else -> parentRole
            }
        }
        var popBackingOnEnd = false

        when (local) {
            "p" -> {
                val agent = (attrs.getValue("ttm:agent") ?: attrs.getValue("agent"))?.trim()
                val secondary = agent.equals("v2", ignoreCase = true)
                val isBg = rawRole == "x-bg"
                current = XmlLineDraft(
                    start = time("begin"),
                    explicitEnd = time("end"),
                    dur = time("dur"),
                    secondary = secondary,
                    backing = isBg,
                )
                savedMain = null
                nextRole = if (isBg) "x-bg" else ""
            }
            "span" -> {
                val active = current
                if (active != null) {
                    if (rawRole == "x-bg" && !active.backing && savedMain == null) {
                        val bgStart = time("begin")
                        val bgEnd = time("end")
                        val bgDur = time("dur")
                        active.finishWord(bgStart ?: active.explicitEnd ?: (active.start ?: 0L))
                        savedMain = active
                        current = XmlLineDraft(
                            start = bgStart,
                            explicitEnd = bgEnd,
                            dur = bgDur,
                            secondary = active.secondary,
                            backing = true,
                        )
                        nextRole = "x-bg"
                        popBackingOnEnd = true
                    } else if (nextRole == "" || nextRole == "x-bg") {
                        val begin = time("begin")
                        if (begin != null) {
                            val wordEnd = time("end") ?: time("dur")?.let { begin + it } ?: -1L
                            active.startWord(begin, wordEnd)
                        }
                    }
                }
            }
        }
        roles += nextRole to popBackingOnEnd
    }

    override fun characters(ch: CharArray, offset: Int, length: Int) {
        val active = current ?: return
        val raw = String(ch, offset, length)
        if (raw.isBlank() && '\n' in raw) return
        when (roles.lastOrNull()?.first) {
            "x-translation" -> active.translation.append(raw)
            "x-roman", "x-romanization" -> active.roman.append(raw)
            else -> active.text.append(raw)
        }
    }

    override fun endElement(uri: String?, localName: String?, qName: String) {
        if (roles.isEmpty()) return
        val (_, popBacking) = roles.removeAt(roles.lastIndex)
        if (popBacking) {
            val bg = current
            val main = savedMain
            savedMain = null
            current = main
            if (bg != null) {
                val mainStart = main?.start ?: main?.words?.firstOrNull()?.startMs
                val mainEnd = main?.explicitEnd ?: main?.dur?.let { d -> mainStart?.let { it + d } }
                bg.build(fallbackStart = mainStart, fallbackEnd = mainEnd)?.let(lines::add)
            }
            return
        }
        if (qName.substringAfter(':') != "p") return
        val finished = current ?: return
        current = null
        savedMain = null
        finished.build()?.let(lines::add)
    }
}
