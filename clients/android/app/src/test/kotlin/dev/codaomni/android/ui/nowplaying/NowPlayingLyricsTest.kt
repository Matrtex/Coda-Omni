// 核对混排歌词字符簇、停顿和偏移重定位。
package dev.codaomni.android.ui.nowplaying

import dev.codaomni.shared.LyricParser
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NowPlayingLyricsTest {
    @Test
    fun mixedScriptsAndEmojiAreNeverSplit() {
        val text = "中文 English 👩‍💻 😀 e\u0301".repeat(20)
        val chunks = lyricBoundaries(text).map { (start, end) -> text.substring(start, end) }
        assertEquals(text, chunks.joinToString(""))
        assertEquals(20, chunks.count { it == "👩‍💻" })
        assertEquals(20, chunks.count { it == "e\u0301" })
    }

    @Test
    fun cursorHoldsDuringPauseAndReanchorsOnSeekOrOffset() {
        val lines = LyricParser.parseLrc("[1000,3000](1000,500,0)甲(2000,1000,0)abc")
        fun cursor(ms: Long, offset: Long = 0) =
            computeLineCharCursor(lines.single(), LyricParser.findCursor(lines, ms, offset), ms, offset)
        assertEquals(1f, cursor(1800))
        assertEquals(2.5f, cursor(2500))
        assertEquals(0.5f, cursor(2000, -750))
        assertEquals(0f, cursor(0))
        val positions = (1000L..3100L step 5L).map { cursor(it) }
        assertTrue(positions.zipWithNext().all { (a, b) -> a <= b })
    }

    @Test
    fun lyricsDefaultLeftAlignedWithBackingScaleAndClearSingleLineHierarchy() {
        assertFalse(DEFAULT_LYRICS_CENTER_ALIGNED)
        assertEquals(0.85f, LYRIC_BACKING_FONT_RATIO, 0.001f)
        val active = lyricFocus(0f, true, false, 0f)
        assertEquals(1.14f, active.scale, 0.001f)
        assertEquals(1f, active.alpha, 0f)
        val neighbor = lyricFocus(1f, false, false, 0f)
        assertTrue(neighbor.alpha in 0.41f..0.43f)
        assertTrue(neighbor.blur in 1.5f..1.7f)
        assertEquals(0.84f, LYRIC_BACKING_BRIGHTNESS, 0f)
        assertEquals(0f, lyricFocus(2f, true, false, 0f).blur, 0f)
        assertTrue(lyricFocus(2f, true, true, 1f).blur > 0f)
    }

    @Test
    fun nativeFollowRetainsVelocityAndResumesAfterReleaseEvenAcrossPause() {
        for (hz in listOf(30, 60, 120)) {
            val state = LyricMotion(0, 20)
            repeat(hz / 5) { state.tick(1f / hz, 1, true) }
            assertEquals(69f * (1f - 3.1f * kotlin.math.exp(-2.1f)), state.offset, 0.001f)
            val before = state.offset
            state.tick(0.001f, 0, true)
            assertTrue(state.offset > before)
            state.drag(80f)
            state.tick(4f, 8, true)
            assertTrue(state.manual)
            state.release(200f)
            state.tick(2.59f, 8, true)
            assertTrue(state.manual)
            state.tick(1f, 10, false)
            assertTrue(state.manual)
            state.tick(0.1f, 10, true)
            assertFalse(state.manual)
            assertTrue(state.offset < 690f)
            state.tick(2f, 10, true)
            assertEquals(690f, state.offset, 0f)
            state.drag(-100f)
            state.release(-1000f)
            state.seek(5)
            assertFalse(state.manual)
            assertEquals(345f, state.offset, 0f)
        }
    }

    @Test
    fun menuChoreographyAndLeadingSpaces() {
        // 封面底栏在前半段完全淡出后，歌词页右下角三点按钮才准备浮现，彻底杜绝同框错位闪现
        assertEquals(1f, computeCoverDeckAlpha(0f), 0.001f)
        assertEquals(0f, computeCoverDeckAlpha(0.40f), 0.001f)
        assertEquals(0f, computeCoverDeckAlpha(LYRICS_MENU_READY_PROGRESS), 0.001f)
        assertTrue(LYRICS_MENU_READY_PROGRESS >= 0.75f)

        // 带前导全角空格/零宽控制符的片头署名行（含单字块 words.size == 1 的 YRC 逐字行）经解析后严格零缩进
        val parsed = LyricParser.parseLrc("[00:00.000]\u200E \u3000作词 : 林夕\n[00:01.000]\uFEFF 作曲 : Angela Lupina/Simon Franglen")
        assertEquals("作词 : 林夕", parsed[0].text)
        assertEquals("作曲 : Angela Lupina/Simon Franglen", parsed[1].text)
        val singleWordYrc = LyricParser.parseLrc("[0,1000](0,1000,0) 作曲 : Linden Jay Berelowitz/Julia Church ")
        assertEquals("作曲 : Linden Jay Berelowitz/Julia Church", singleWordYrc.single().text)
        assertEquals("作曲 : Linden Jay Berelowitz/Julia Church", singleWordYrc.single().words.single().text)
    }

    @Test
    fun horizontalLyricsOrbsFitStandardAndCompactWidthsWithoutOverlap() {
        val standard = computeLyricsOrbRowMetrics(412f)
        val compact = computeLyricsOrbRowMetrics(320f)
        // 3 颗高频功能球 + 1 颗触发球共 4 球横向排布，总宽稳落于窄屏/常规屏安全区内
        assertTrue(standard.orbSizeDp * 4f + standard.orbGapDp * 3f + 40f <= 280f)
        assertTrue(compact.orbSizeDp * 4f + compact.orbGapDp * 3f + 40f <= 260f)
        assertTrue(standard.orbGapDp >= 10f)
        assertTrue(compact.orbGapDp >= 8f)
    }

    @Test
    fun enhancedLrcNeverLeaksInlineTimestampsEvenWhenEarlierThanLineStart() {
        // 行内增强 LRC 时间戳早于行首时间戳（如 [00:22.00]<00:21.975>素胚勾勒出青花）必须干净剥离，绝不展示原始标签
        val singleEarlier = LyricParser.parseLrc("[00:22.00]<00:21.975>素胚勾勒出青花")
        assertEquals(1, singleEarlier.size)
        assertEquals("素胚勾勒出青花", singleEarlier.single().text)
        assertFalse(singleEarlier.single().text.contains("<"))

        val wordTimed = LyricParser.parseLrc("[00:22.00]<00:21.975>素<00:22.350>胚<00:22.700>勾")
        assertEquals("素胚勾", wordTimed.single().text)
        assertEquals(listOf("素", "胚", "勾"), wordTimed.single().words.map { it.text })
        assertTrue(wordTimed.single().words.zipWithNext().all { (a, b) -> a.startMs <= b.startMs })

        // 乱序或带偏移的增强 LRC 行内标签同样不得泄漏
        val outOfOrder = LyricParser.parseLrc("[offset:500]\n[00:10.00]<00:10.500>前<00:10.200>后")
        assertEquals("前后", outOfOrder.single().text)
        assertFalse(outOfOrder.single().text.contains("<"))
    }

    @Test
    fun backdropScrimMatchesV012TranslucencyAndNeverRevertsToMuddyDarkBlanket() {
        val (topDark, midDark, bottomDark) = computeBackdropScrimStops(isBrightCover = false)
        val (topBright, midBright, bottomBright) = computeBackdropScrimStops(isBrightCover = true)
        // 严格还原 tag v0.1.2 (4d598322) 的 0x2E/0x46/0x6A 与 0x5E/0x74/0x90 通透护字参数，绝不回退到 1963175d 的 0x85..0x96 灰闷暗幕
        assertEquals(0x2E / 255f, topDark.alpha, 0.005f)
        assertEquals(0x46 / 255f, midDark.alpha, 0.005f)
        assertEquals(0x6A / 255f, bottomDark.alpha, 0.005f)
        assertEquals(0x5E / 255f, topBright.alpha, 0.005f)
        assertEquals(0x74 / 255f, midBright.alpha, 0.005f)
        assertEquals(0x90 / 255f, bottomBright.alpha, 0.005f)
    }
}
