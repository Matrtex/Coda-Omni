// 按层级解析 TTML，跳过整棵背景声子树，保留主唱的行内标点和空格。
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
        handler.lines.sortedBy { it.startMs }
    }.getOrDefault(emptyList())
}

private class TimedXmlHandler : DefaultHandler() {
    val lines = mutableListOf<LyricLineModel>()
    private val roles = mutableListOf<String>()
    private val text = StringBuilder()
    private val translation = StringBuilder()
    private val roman = StringBuilder()
    private val words = mutableListOf<LyricWordModel>()
    private var start: Long? = null
    private var end = 0L
    private var secondary = false
    private var previous = 0

    override fun startElement(uri: String?, localName: String?, qName: String, attrs: Attributes) {
        val parent = roles.lastOrNull().orEmpty()
        val role = attrs.getValue("ttm:role") ?: attrs.getValue("role")
        roles += if (parent.isNotEmpty()) parent else when (role) {
            "x-bg", "x-translation", "x-roman", "x-romanization" -> role
            else -> ""
        }
        if (roles.last() == "x-bg") return
        fun time(key: String) = attrs.getValue(key)?.takeIf { it.isNotBlank() }?.let(LyricParser::timestamp)
        when (qName.substringAfter(':')) {
            "p" -> {
                val begin = time("begin") ?: return
                start = begin
                end = time("end") ?: (begin + 4000L)
                secondary = attrs.getValue("ttm:agent") == "v2"
                text.clear()
                translation.clear()
                roman.clear()
                words.clear()
                previous = 0
            }
            "span" -> {
                if (start == null || roles.last().isNotEmpty()) return
                val begin = time("begin") ?: return
                finishWord(begin)
                words += LyricWordModel("", begin, time("end") ?: -1L)
            }
        }
    }

    override fun characters(ch: CharArray, offset: Int, length: Int) {
        if (start == null) return
        val raw = String(ch, offset, length)
        if (raw.isBlank() && '\n' in raw) return
        when (roles.lastOrNull()) {
            "x-bg" -> return
            "x-translation" -> translation.append(raw)
            "x-roman", "x-romanization" -> roman.append(raw)
            else -> text.append(raw)
        }
    }

    private fun finishWord(next: Long) {
        if (words.isEmpty()) return
        val word = words.removeAt(words.lastIndex)
        val part = text.substring(previous)
        if (part.isNotEmpty()) {
            val until = if (word.endMs < 0) next else word.endMs
            words += word.copy(text = part, endMs = maxOf(word.startMs + 1L, until))
        }
        previous = text.length
    }

    override fun endElement(uri: String?, localName: String?, qName: String) {
        roles.removeAt(roles.lastIndex)
        if (qName.substringAfter(':') != "p") return
        val begin = start ?: return
        start = null
        finishWord(end)
        val plain = text.toString().trim()
        if (plain.isEmpty()) return
        if (words.isNotEmpty()) {
            words[0] = words.first().copy(text = words.first().text.trimStart())
            words[words.lastIndex] = words.last().copy(text = words.last().text.trimEnd())
        }
        lines += LyricLineModel(
            begin, maxOf(end, begin + 1), plain, words = words.toList(),
            translation = translation.toString().trim().ifBlank { null },
            romanization = roman.toString().trim().ifBlank { null },
            isSecondaryAgent = secondary,
        )
    }
}
