// 验证 v0.1.22 UI 重构核心行为：iOS 非对称滞回防抖底栏融合、右滑收球锁定、歌手主色自动反色与艺术字规则。

package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.components.DockMergeController
import dev.codaomni.android.ui.components.DockMergePolicy
import dev.codaomni.android.ui.components.DockScrollEvent
import dev.codaomni.android.ui.screens.ArtisticTitleStyle
import dev.codaomni.android.ui.screens.extractArtistTonePalette
import dev.codaomni.android.ui.screens.resolveArtisticStyle
import dev.codaomni.android.ui.screens.shouldEnableArtisticTitle
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class V0122UiRefactorTest {
    @Test
    fun dockMergeRequiresSustainedDownwardScrollPastTopSafeZone() {
        var nowMs = 1_000L
        val controller = DockMergeController(clockMs = { nowMs })
        assertFalse(controller.merged)

        // 顶部安全区（< 48dp）内小幅下滚不触发收起
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 18f, deltaDp = 18f), playerExpanded = true)
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 42f, deltaDp = 24f), playerExpanded = true)
        assertFalse(controller.merged)

        // 离开顶部安全区但累计下滚不足 64dp 时仍保持展开
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 72f, deltaDp = 30f), playerExpanded = true)
        assertFalse(controller.merged)

        // 累计有效下滚超过 64dp 后触发平滑融合
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 112f, deltaDp = 40f), playerExpanded = true)
        assertTrue(controller.merged)
    }

    @Test
    fun dockMergeStaysStableOnSmallUpwardScrollAndMicroJitter() {
        var nowMs = 1_000L
        val controller = DockMergeController(clockMs = { nowMs })

        // 先触发收起融合态
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 160f, deltaDp = 80f), playerExpanded = true)
        assertTrue(controller.merged)

        // 冷却期（< 320ms）内即使大幅回滑也不抖动弹回（防鬼畜）
        nowMs += 150L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 120f, deltaDp = -140f), playerExpanded = true)
        assertTrue(controller.merged)

        // 超过冷却期后，轻度/中度向上滚动（< 104dp）与微抖仍保持收起稳定，绝不立刻弹出
        nowMs += DockMergePolicy.MIN_STATE_DWELL_MS
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 260f, deltaDp = -1.2f), playerExpanded = true)
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 240f, deltaDp = -20f), playerExpanded = true)
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 190f, deltaDp = -50f), playerExpanded = true)
        assertTrue(controller.merged)

        // 只有持续明显向上滚动达到 104dp 阈值后才平滑展开
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 140f, deltaDp = -40f), playerExpanded = true)
        assertFalse(controller.merged)
    }

    @Test
    fun dockMergeIgnoresIdleLayoutTicksAndBottomBounceButRestoresAtTopOrNavTap() {
        var nowMs = 2_000L
        val controller = DockMergeController(clockMs = { nowMs })

        // 非主动滚动期间的布局位移不触发收起
        controller.onScroll(
            DockScrollEvent(distanceFromTopDp = 200f, deltaDp = 120f, isScrolling = false),
            playerExpanded = true,
        )
        assertFalse(controller.merged)

        // 主动下滚进入融合态
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 200f, deltaDp = 76f), playerExpanded = true)
        assertTrue(controller.merged)

        // 触底瞬间轻微反向回弹被忽略
        nowMs += 500L
        controller.onScroll(
            DockScrollEvent(distanceFromTopDp = 420f, deltaDp = -10f, atBottomEdge = true),
            playerExpanded = true,
        )
        assertTrue(controller.merged)

        // 主动点击左侧导航小球立即展开，并在冷却期内抵抗误触下滚
        controller.expandNav()
        assertFalse(controller.merged)
        nowMs += 120L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 300f, deltaDp = 90f), playerExpanded = true)
        assertFalse(controller.merged)

        // 冷却后再次收起，滑回页面顶部（<= 8dp）立即恢复双行分离态
        nowMs += 400L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 300f, deltaDp = 80f), playerExpanded = true)
        assertTrue(controller.merged)
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 4f, deltaDp = -12f), playerExpanded = true)
        assertFalse(controller.merged)
    }

    @Test
    fun rightSwipedCollapsedMiniPlayerLocksOutMergeOnScrollDown() {
        var nowMs = 1_000L
        val controller = DockMergeController(clockMs = { nowMs })
        // 用户直接右滑收起播放胶囊为小球后，下滑必须保持原样不触发合并
        controller.onPlayerExpandedChanged(false)
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 220f, deltaDp = 120f), playerExpanded = false)
        assertFalse(controller.merged)

        // 即使原本处于合并态，右滑收起后立即退出合并且后续下滑不再合并
        nowMs += 500L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 220f, deltaDp = 90f), playerExpanded = true)
        assertTrue(controller.merged)
        controller.onPlayerExpandedChanged(false)
        assertFalse(controller.merged)
        nowMs += 500L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 320f, deltaDp = 120f), playerExpanded = false)
        assertFalse(controller.merged)
    }

    @Test
    fun artistToneExtractsBrightAndDarkAdaptiveContrast() {
        val brightBmp = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color(0xFFF3ECAE).toArgb())
        }.asImageBitmap()
        val brightTone = extractArtistTonePalette(brightBmp, "bright-artist", isLight = true)
        assertTrue(brightTone.contrast.isBrightBackdrop)

        val darkBmp = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color(0xFF18222B).toArgb())
        }.asImageBitmap()
        val darkTone = extractArtistTonePalette(darkBmp, "dark-artist", isLight = false)
        assertFalse(darkTone.contrast.isBrightBackdrop)
    }

    @Test
    fun artisticTitleMatchesStylesDeterministically() {
        assertTrue(shouldEnableArtisticTitle("Taylor Swift"))
        assertTrue(shouldEnableArtisticTitle("GIVEON"))
        assertEquals(ArtisticTitleStyle.REGAL_WIDE_SERIF, resolveArtisticStyle("GIVEON"))
        assertEquals(ArtisticTitleStyle.CJK_EDITORIAL, resolveArtisticStyle("周杰伦"))
    }
}
