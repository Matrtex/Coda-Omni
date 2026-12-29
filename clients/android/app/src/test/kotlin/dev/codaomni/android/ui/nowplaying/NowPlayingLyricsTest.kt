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
        val focusedAlpha = computeLyricRowTargetAlpha(
            isFocused = true, isBackingActive = false, isBackingLine = false, isBrowsingClear = false, dist = 0,
        )
        val neighborAlpha = computeLyricRowTargetAlpha(
            isFocused = false, isBackingActive = false, isBackingLine = false, isBrowsingClear = false, dist = 1,
        )
        val activeBackingAlpha = computeLyricRowTargetAlpha(
            isFocused = false, isBackingActive = true, isBackingLine = true, isBrowsingClear = false, dist = 1,
        )
        assertEquals(1.0f, focusedAlpha, 0.001f)
        assertTrue(neighborAlpha in 0.36f..0.46f)
        assertTrue(activeBackingAlpha in 0.75f..0.90f && activeBackingAlpha < focusedAlpha)
    }

    @Test
    fun lyricBlurGradientAndMenuChoreographyAreGentleAndNonOverlapping() {
        // 紧邻上下 1~2 行渐进失焦、柔和可读，绝不隔两行就糊成一团
        val blur0 = computeLyricRowTargetBlurDp(motion = true, isActiveRow = true, isBrowsingClear = false, dist = 0)
        val blur1 = computeLyricRowTargetBlurDp(motion = true, isActiveRow = false, isBrowsingClear = false, dist = 1)
        val blur2 = computeLyricRowTargetBlurDp(motion = true, isActiveRow = false, isBrowsingClear = false, dist = 2)
        val blur5 = computeLyricRowTargetBlurDp(motion = true, isActiveRow = false, isBrowsingClear = false, dist = 5)
        assertEquals(0f, blur0, 0.001f)
        assertTrue(blur1 in 0.4f..1.0f)
        assertTrue(blur2 in 1.2f..1.9f && blur2 > blur1)
        assertTrue(blur5 in 3.0f..4.0f && blur5 > blur2)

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
