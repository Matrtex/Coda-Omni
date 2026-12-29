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
            <span begin="3s" end="4s">和声</span><span begin="4s" end="5s">和声二</span></span><span ttm:role="x-translation">译文</span>
            <span ttm:role="x-roman">abc</span></p><p begin="">错误时间</p></body></tt>
        """.trimIndent()
        val lines = LyricParser.parseTtml(ttml)
        assertEquals(2, lines.size)
        val main = lines[0]
        val backing = lines[1]
        assertEquals("A B&C", main.text)
        assertEquals(main.text, main.words.joinToString("") { it.text })
        assertEquals(6000L, main.endMs)
        assertEquals("译文", main.translation)
        assertEquals("abc", main.romanization)
        assertTrue(main.isSecondaryAgent)
        assertTrue(!main.isBacking)

        assertEquals("和声和声二", backing.text)
        assertTrue(backing.isBacking)
        assertEquals(2, backing.words.size)
        assertEquals(3000L, backing.startMs)
        assertEquals(5000L, backing.endMs)
        // 叠唱时主句保持焦点，伴唱按真实时间独立扫光；跳过空和声避免异常空行
        assertEquals(0, LyricParser.resolveFocusIndex(lines, 1, 3500L))
        assertTrue(LyricParser.isBackingActive(backing, 3500L))
        assertTrue(!LyricParser.isBackingActive(backing, 5500L))

        val blankBg = """<tt><p begin="1s" end="4s">主唱<span ttm:role="x-bg">   &#x200B; </span></p></tt>"""
        assertEquals(1, LyricParser.parseTtml(blankBg).size)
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

    @Test
    fun offsetMonotonicWordsTtmlDurQrcXmlKrcLanguageAndRedundantTranslation() {
        // 1. [offset:±ms] 正负偏移与 Enhanced LRC 同步偏移
        val lrcAhead = LyricParser.parseLrc("[offset:500]\n[00:00.30]开头\n[00:02.00]<00:02.00>星<00:02.60>光<00:03.00>")
        assertEquals(listOf(0L, 1500L), lrcAhead.map { it.startMs })
        assertEquals(1500L, lrcAhead[1].words[0].startMs)
        assertEquals(2100L, lrcAhead[1].words[1].startMs)

        // 2. 逐字时间戳倒挂/重叠单调修正
        val inverted = LyricParser.parseYrc("[1000,2000](1000,600,-1)你(1500,500,0)好(1400,800,0)呀")
        val words = inverted.single().words
        assertEquals("你好呀", inverted.single().text)
        assertEquals(listOf(1000L to 1500L, 1500L to 2000L, 2000L to 2200L), words.map { it.startMs to it.endMs })
        assertEquals(2, LyricParser.findCursor(inverted, 2100L).wordIndex)

        // 3. TTML 支持 dur、缺省 p@begin 与无前缀 agent="V2"
        val ttml = """<tt><body><p dur="3s" agent="V2"><span begin="2s" dur="1s">缺省</span><span role="x-translation">缺省</span></p></body></tt>"""
        val tl = LyricParser.parseTtml(ttml).single()
        assertEquals(2000L, tl.startMs)
        assertEquals(5000L, tl.endMs)
        assertTrue(tl.isSecondaryAgent)
        assertEquals(null, tl.translation)

        // 4. QRC XML 解包与偏移
        val qrcXml = """<QrcInfos><Lyric_1 LyricContent="[offset:-200]&#10;[1000,500](甲(1000,500))"/></QrcInfos>"""
        val ql = LyricParser.parseLrc(qrcXml).single()
        assertEquals(1200L, ql.startMs)
        assertEquals("(甲)", ql.text)

        // 5. KRC 内嵌 [language:] 翻译/音译提取与冗余翻译抑制
        val langJson = """{"content":[{"type":1,"lyricContent":[["Hello"],["星河万里"]]},{"type":0,"lyricContent":[["he"],["xing","he"]]}]}"""
        val langB64 = java.util.Base64.getEncoder().encodeToString(langJson.toByteArray(Charsets.UTF_8))
        val krc = "[language:$langB64]\n[1000,800]<0,800,0>Hello\n[2000,1000]<0,500,0>星<500,500,0>河"
        val kl = LyricParser.parseKrc(krc)
        assertEquals(listOf(null, "星河万里"), kl.map { it.translation })
        assertEquals(listOf("he", "xing he"), kl.map { it.romanization })

        // 6. 外部双轨对齐抑制与原文一致的冗余译文
        val aligned = LyricParser.parseLrc(
            "[00:01.00]Hello World\n[00:05.00]Good Night",
            "[00:01.00]  hello   world\n[00:05.00]晚安",
        )
        assertEquals(listOf(null, "晚安"), aligned.map { it.translation })
    }
}
