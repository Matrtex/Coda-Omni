// 使用合成文本验证逐字格式优先级、双轨对齐、实体与声部、停顿和加载结果。
package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LyricParserTest {
    private val plain = "[00:01]行词"
    private val yrc = "[1000,2000](1000,500,0)甲(2000,1000,0)乙"
    private val qrc = "[1000,2000]甲(1000,500)乙(2000,1000)"
    private val krc = "[1000,2000]<0,500,0>甲<1000,1000,0>乙"
    private val xml = """<tt><p begin="1s" end="3s"><span begin="1s" end="1.5s">甲</span><span begin="2s" end="3s">乙</span></p></tt>"""

    @Test
    fun prefersValidTimingAndKeepsAlternateTracks() {
        val root = JSONObject().put("main", JSONObject().put("text", plain))
            .put("yrc", "损坏").put("qrc", JSONObject().put("text", qrc))
            .put("trans", JSONObject().put("lyric", "[00:01]译"))
            .put("roma", "[00:01]abc")
        val picked = LyricPayload.extract(JSONObject().put("lyrics", root))
        assertEquals(qrc, picked.main)
        assertEquals("译", picked.parse().single().translation)
        assertEquals("abc", picked.parse().single().romanization)
        assertEquals(yrc, LyricPayload.extract(root.put("main", yrc)).main)
        for ((field, raw) in listOf("yrc" to yrc, "qrc" to qrc, "krc" to krc, "ttml" to xml,
            "lrcx" to "[00:01]甲<0,500>乙<1000,1000>", "verbatim" to yrc)) {
            val data = JSONObject().put("lrc", plain).put(field, raw).put("tlyric", "[00:01]译")
                .put("romalrc", JSONObject().put("text", "[00:01]读"))
            val lines = LyricPayload.extract(data).parse()
            val line = lines.single()
            assertEquals(field, "甲乙", line.text)
            assertEquals("译", line.translation)
            assertEquals("读", line.romanization)
            assertEquals(3000L, line.endMs)
            assertEquals(0.5f, LyricParser.findCursor(lines, 1250).wordProgress)
            assertEquals(1f, LyricParser.findCursor(lines, 1750).wordProgress)
            assertEquals(1, LyricParser.findCursor(lines, 2000, 500).wordIndex)
            assertEquals(0.5f, LyricParser.findCursor(lines, 2000, 500).wordProgress)
            assertEquals(-1, LyricParser.findCursor(lines, 1200, -500).lineIndex)
        }
        assertEquals(plain, LyricPayload.extract(JSONObject().put("main", plain).put("yrc", "无效")).main)
        assertEquals(plain, LyricPayload.extract(plain).main)
    }

    @Test
    fun nestedBackingVocalsAndEntities() {
        val ttml = """
            <tt><body><p begin="0s" end="6000ms" ttm:agent="v2">
            <span begin="1s">A</span> <span begin="2s">B&amp;C</span><span ttm:role="x-bg">
            <span begin="3s">和声</span><span begin="4s">和声二</span></span><span ttm:role="x-translation">译文</span>
            <span ttm:role="x-roman">abc</span></p><p begin="">错误时间</p></body></tt>
        """.trimIndent()
        val line = LyricParser.parseTtml(ttml).single()
        assertEquals("A B&C", line.text)
        assertEquals(line.text, line.words.joinToString("") { it.text })
        assertEquals(6000L, line.endMs)
        assertEquals("译文", line.translation)
        assertEquals("abc", line.romanization)
        assertTrue(line.isSecondaryAgent)
        assertTrue(LyricParser.parseTtml("""<!DOCTYPE tt [<!ENTITY x "外部">]><tt><p begin="1s">&x;</p></tt>""").isEmpty())
    }

    @Test
    fun enhancedAndExactMatchesBeforeNearby() {
        val lines = LyricParser.parseLrc(
            "[00:01]甲\n[00:01.4]乙\n[00:02]\n[00:03]<00:03>（a）<00:04>中😀<00:05>",
            "[00:01.2]译一\n[00:01.4]译二", "[00:01.39]yi",
        )
        assertEquals(listOf("译一", "译二", null), lines.map { it.translation })
        assertEquals(listOf(null, "yi", null), lines.map { it.romanization })
        assertEquals(2000L, lines[1].endMs)
        assertEquals(2, lines.last().words.size)
        assertEquals("（a）中😀", lines.last().text)
        assertEquals("(a) < b", LyricParser.parseLrc("[10,500](10,500,0)(a) < b").single().text)
        assertEquals("(甲)", LyricParser.parseLrc("[1000,500](甲(1000,500))").single().text)
        assertEquals("前(甲)", LyricParser.parseLrc("[1000,500]前<100,400,0>(甲)").single().text)
    }

    @Test
    fun emptyAndInstrumentalAreDifferentTerminalResults() {
        val marked = LyricPayload.extract(JSONObject().put("instrumental", true))
        assertEquals(LyricStatus.INSTRUMENTAL, marked.status(marked.parse()))
        assertEquals(LyricStatus.EMPTY, LyricPayload().status(emptyList()))
        assertEquals(LyricStatus.READY, marked.status(LyricParser.parseLrc(plain)))
        assertEquals("正在加载歌词…", LyricStatus.LOADING.message)
        assertEquals("暂无同步歌词", LyricStatus.EMPTY.message)
        assertEquals(5, LyricStatus.entries.map { it.message }.distinct().size)
    }
}
