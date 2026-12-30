// 验证 v0.1.22 UI 重构核心行为：iOS 非对称滞回防抖底栏融合、右滑收球锁定、歌手主色自动反色与艺术字规则。

package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.components.AppPageMotion
import dev.codaomni.android.ui.components.DockMergeController
import dev.codaomni.android.ui.components.DockMergePolicy
import dev.codaomni.android.ui.components.DockScrollEvent
import dev.codaomni.android.ui.components.DockVisualStyle
import dev.codaomni.android.ui.components.IndexRadii
import dev.codaomni.android.ui.components.IndexSlotIconSpec
import dev.codaomni.android.ui.components.Ios27GlassOptics
import dev.codaomni.android.ui.components.ThemeWaveController
import dev.codaomni.android.ui.components.ThemeWaveStage
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.platformAccent
import dev.codaomni.android.ui.components.segmentThumbFill
import dev.codaomni.android.ui.components.segmentThumbTopHighlight
import dev.codaomni.android.ui.components.segmentTrackFill
import dev.codaomni.android.ui.components.subtitleInk
import dev.codaomni.android.ui.screens.*
import androidx.compose.ui.unit.dp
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
    fun mergedDockSurvivesTabSwitchAndEveryFrameOfFirstDownScroll() {
        var now = 1000L
        val dock = DockMergeController { now }
        fun scroll(offset: Float, delta: Float, moving: Boolean = true) {
            dock.onScroll(DockScrollEvent(offset, delta, moving), playerExpanded = true)
        }
        scroll(420f, 80f)
        now += 400
        scroll(330f, -90f)
        dock.onTabChanged()
        scroll(300f, -18f)
        assertTrue(dock.merged)
        dock.onTabChanged()
        scroll(0f, -300f, false)
        assertTrue(dock.merged)
        for ((offset, delta) in listOf(0f to 0f, 0f to -1f, 3f to 3f, 8f to 5f, 18f to 10f, 24f to 6f, 90f to 66f)) {
            now += 48
            scroll(offset, delta)
            assertTrue("首滑在 $offset 意外展开", dock.merged)
        }
        scroll(12f, -78f)
        assertFalse(dock.merged)
        now += 400
        scroll(68f, 56f)
        dock.onTabChanged()
        scroll(90f, 20f)
        assertFalse(dock.merged)
        scroll(140f, 50f)
        assertTrue(dock.merged)
    }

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

        // 冷却后再次收起，切入新页面（如搜索页）首次挂载于顶部且静止零位移时不强制展开底栏
        nowMs += 400L
        controller.onScroll(DockScrollEvent(distanceFromTopDp = 300f, deltaDp = 80f), playerExpanded = true)
        assertTrue(controller.merged)
        controller.onScroll(
            DockScrollEvent(distanceFromTopDp = 0f, deltaDp = 0f, isScrolling = false),
            playerExpanded = true,
        )
        assertTrue(controller.merged)

        // 主动滑回页面顶部（<= 8dp）立即恢复双行分离态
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
        val brightTone = baseTone(analyzeCoverMood(brightBmp, true), true)
        assertTrue(brightTone.contrast.isBrightBackdrop)

        val darkBmp = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color(0xFF18222B).toArgb())
        }.asImageBitmap()
        val darkTone = baseTone(analyzeCoverMood(darkBmp, false), false)
        assertFalse(darkTone.contrast.isBrightBackdrop)
    }

    @Test
    fun artisticTitleRequiresCertifiedScriptAndFitsCompactPane() {
        assertEquals(null, analyzeTitleText("Taylor Swift").error)
        assertEquals(Reject.UNSUPPORTED_SCRIPT, analyzeTitleText("周杰伦").error)
        assertTrue(heroLayout(855f, 381f, 1f).image >= 96)
        assertTrue(heroLayout(320f, 360f, 2f).compact)
        assertFalse(heroLayout(360f, 800f, 1f).compact)
    }

    @Test
    fun dockVisualStyleDefaultsToPlanAAndResolvesPlanC() {
        assertEquals(DockVisualStyle.PLAN_A, DockVisualStyle.fromId(null))
        assertEquals(DockVisualStyle.PLAN_A, DockVisualStyle.fromId(""))
        assertEquals(DockVisualStyle.PLAN_A, DockVisualStyle.fromId("unknown"))
        assertEquals(DockVisualStyle.PLAN_A, DockVisualStyle.fromId("plan_a"))
        assertEquals(DockVisualStyle.PLAN_C, DockVisualStyle.fromId("plan_c"))
    }

    @Test
    fun darkSegmentedThumbUsesMatteGrayConcentricSquircleAndSubtleTopHighlight() {
        assertEquals(14.dp, IndexRadii.SegmentTrack)
        assertEquals(3.dp, IndexRadii.SegmentInset)
        assertEquals(IndexRadii.SegmentTrack - IndexRadii.SegmentInset, IndexRadii.SegmentThumb)
        assertEquals(Color(0xFF28292F), segmentTrackFill(isLight = false))
        assertEquals(Color(0xFF4A4C56), segmentThumbFill(isLight = false))
        assertEquals(Color(0xFFFCFCFE), segmentThumbFill(isLight = true))
        assertEquals(0.08f, segmentThumbTopHighlight(isLight = false).alpha, 0.005f)
    }

    @Test
    fun instantThemeTransitionNeverBlocksRapidToggles() {
        val controller = ThemeWaveController()
        controller.transitionInstant(Color(0xFF0E0F12), reducedEffects = false)
        assertFalse(controller.isRunning)
        assertTrue(controller.stage is ThemeWaveStage.InstantFade)
        val firstId = (controller.stage as ThemeWaveStage.InstantFade).id
        controller.transitionInstant(Color(0xFFF6F7F9), reducedEffects = false)
        assertFalse(controller.isRunning)
        val secondId = (controller.stage as ThemeWaveStage.InstantFade).id
        assertTrue(secondId > firstId)
        controller.finish(firstId)
        assertTrue(controller.stage is ThemeWaveStage.InstantFade)
        controller.finish(secondId)
        assertEquals(ThemeWaveStage.Idle, controller.stage)
    }

    @Test
    fun coverPickerPrefersPhotoPickerAndFallsBackGracefully() {
        val calls = mutableListOf<String>()
        assertTrue(
            launchCoverPicker(
                photoPickerSupported = true,
                launchPhotoPicker = { calls.add("photo_picker") },
                launchFallback = { calls.add("open_document") },
            ),
        )
        assertEquals(listOf("photo_picker"), calls)

        calls.clear()
        assertTrue(
            launchCoverPicker(
                photoPickerSupported = false,
                launchPhotoPicker = { calls.add("photo_picker") },
                launchFallback = { calls.add("open_document") },
            ),
        )
        assertEquals(listOf("open_document"), calls)

        calls.clear()
        assertTrue(
            launchCoverPicker(
                photoPickerSupported = true,
                launchPhotoPicker = { error("ActivityNotFound") },
                launchFallback = { calls.add("open_document") },
            ),
        )
        assertEquals(listOf("open_document"), calls)
    }

    @Test
    fun appPageMotionMaintainsUnifiedPushAndPopTimings() {
        assertEquals(260, AppPageMotion.PushDurationMs)
        assertEquals(230, AppPageMotion.PopDurationMs)
        assertEquals(120, AppPageMotion.ReducedDurationMs)
    }

    @Test
    fun brandMarkUsesUnifiedCoralRedAccentTokens() {
        assertEquals(Color(0xFFE52240), LiquidGlassSpec.of(true).platformAccent)
        assertEquals(Color(0xFFFA2D48), LiquidGlassSpec.of(false).platformAccent)
    }

    @Test
    fun bSideSlotIconsUseBareSfSymbolSlotGeometry() {
        assertEquals(24.dp, IndexSlotIconSpec.SlotSize)
        assertEquals(20.dp, IndexSlotIconSpec.GlyphSize)
        assertTrue(IndexSlotIconSpec.GlyphSize < IndexSlotIconSpec.SlotSize)
        assertTrue(IndexSlotIconSpec.StrokeRatio in 0.085f..0.095f)
    }

    @Test
    fun lightModeUsesPureBlackPrimaryInkCrispGreySubtitleAndLuminousWhiteGlass() {
        val light = LiquidGlassSpec.Light
        assertEquals(Color(0xFF000000), light.foregroundInk)
        assertEquals(Color(0xFF6E6E73), light.subtitleInk)
        assertTrue(Ios27GlassOptics.DockBlurDp in 1.dp..2.5.dp)
        assertTrue(Ios27GlassOptics.MiniPlayerBlurDp in 1.dp..2.5.dp)
        val contrast = Ios27GlassOptics.LightBlackLiftContrast
        val black = 0.5f * (1f - contrast) + Ios27GlassOptics.LightBlackLiftBrightness
        assertEquals(0.40f, black, 0.001f)
        assertEquals(1.02f, black + contrast, 0.001f)
        assertTrue(Ios27GlassOptics.LightBlackLiftSaturation in 1.20f..1.25f)
        val dockVeil = Ios27GlassOptics.dockSurfaceColor(isLight = true)
        assertTrue(dockVeil.red >= 0.96f && dockVeil.green >= 0.96f && dockVeil.blue >= 0.96f)
        assertTrue(dockVeil.alpha in 0.20f..0.28f)
        val miniVeil = Ios27GlassOptics.miniPlayerSurfaceColor(isLight = true)
        assertEquals(0.28f, miniVeil.alpha, 0.003f)
        val darkVeil = Ios27GlassOptics.dockSurfaceColor(isLight = false)
        assertTrue(darkVeil.red <= 0.12f && darkVeil.alpha in 0.28f..0.42f)
    }
}
