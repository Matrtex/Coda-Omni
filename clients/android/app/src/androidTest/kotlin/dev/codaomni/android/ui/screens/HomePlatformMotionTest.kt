// 使用可控帧时钟检查平台展开、首尾对齐以及连续点按后的实际屏幕坐标。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.shared.SongModel
import dev.codaomni.android.ui.components.LiquidGlassSpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import kotlin.math.abs

class HomePlatformMotionTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun shelvesReachSafeEndButLeaveTrailingSpaceAfterLastCard() {
        rule.setContent {
            val context = LocalContext.current
            CompositionLocalProvider(LocalDensity provides Density(1f)) {
                Box(Modifier.size(380.dp, 960.dp).padding(start = 12.dp, end = 24.dp)) {
                    HomeScreen(
                        feedState = remember { AppFeedState(AndroidLocalStore(context)) },
                        homeListState = rememberLazyListState(), authPlatforms = emptyList(),
                        localTracks = List(8) { SongModel("local-$it", title = "样本$it") },
                        activeSongKey = null, activePlaylistKey = null, isPlaying = false, isLight = true,
                        onSelectSource = {}, onRetry = {}, onPlayTracks = { _, _, _ -> },
                        onEnqueueNext = {}, onOpenPlatforms = {}, onImportLocalAudio = {},
                    )
                }
            }
        }
        val rows = rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.HorizontalScrollAxisRange))
        val editorial = rows[0]
        val bounds = editorial.fetchSemanticsNode().boundsInRoot
        assertEquals(30f, bounds.left, 0.5f)
        assertEquals(356f, bounds.right, 0.5f)
        assertEquals(bounds.left, rule.onNodeWithText("为你精选").fetchSemanticsNode().boundsInRoot.left, 0.5f)
        editorial.performScrollToIndex(7)
        val tail = editorial.fetchSemanticsNode().children.last().boundsInRoot
        assertEquals(172f, tail.width, 0.5f)
        assertEquals(20f, bounds.right - tail.right, 0.5f)
    }

    @Test
    fun switchAndInterrupt() {
        val selected = mutableStateOf("全部")
        val entries = listOf("全部", "Music", "云", "长名称测试", "音符", "主题", "推荐", "末尾")
            .map { PlatformRailSpec(it, it, glyph = it.take(1)) }
        rule.setContent {
            Box(Modifier.width(280.dp)) {
                HomePlatformRail(entries, selected.value, LiquidGlassSpec.of(true)) { selected.value = it }
            }
        }
        rule.waitForIdle()
        rule.mainClock.autoAdvance = false
        fun x(name: String) = rule.onNodeWithText(name).getUnclippedBoundsInRoot().left.value
        val leading = x("全部")
        rule.onNodeWithText("Music").performClick()
        val frames = List(25) {
            rule.mainClock.advanceTimeByFrame()
            x("Music")
        }
        assertTrue("对齐过程发生反向跳动 $frames", frames.zipWithNext().all { (a, b) -> b <= a + 0.6f })
        assertTrue("首项没有对齐 $frames", abs(frames.last() - leading) < 1f)
        assertTrue("结束后又修正了位置 $frames", frames.takeLast(4).distinct().size == 1)
        rule.onNodeWithText("长名称测试").performClick()
        rule.mainClock.advanceTimeBy(96)
        val interrupted = x("云")
        rule.onNodeWithText("云").performClick()
        val pressed = x("云")
        rule.mainClock.advanceTimeByFrame()
        assertEquals("滚动期间未接收到点击", "云", selected.value)
        val first = x("云")
        assertTrue("中断后发生跳动 $interrupted -> $pressed -> $first", abs(interrupted - first) < 1f)
        val resumed = List(25) {
            rule.mainClock.advanceTimeByFrame()
            x("云")
        }
        assertTrue("中断后出现回退 $resumed", resumed.zipWithNext().all { (a, b) -> b <= a + 0.6f })
        rule.mainClock.advanceTimeBy(500)
        assertTrue("快速切换后未对齐 目标 $leading 实际 $resumed", abs(x("云") - leading) < 1f)
        assertTrue("中断后出现二次滚动 $resumed", resumed.takeLast(4).all { it == x("云") })
        rule.runOnIdle { selected.value = "末尾" }
        rule.mainClock.advanceTimeBy(500)
        val last = x("末尾")
        assertTrue("末项超出视口 $last", last in (leading + 1f)..(leading + 236f))
        rule.mainClock.advanceTimeBy(400)
        assertTrue("尾项二次滚动", last == x("末尾"))
    }

    @Test
    fun longLabelUsesTheSameProgressAsScrollAndCollapse() {
        val longName = "很长的平台名称需要稳定显示省略号并收起"
        val selected = mutableStateOf("全部")
        val entries = listOf("全部", longName, "一", "二", "三", "四", "五", "六")
            .map { PlatformRailSpec(it, it, glyph = it.take(1)) }
        rule.setContent {
            Box(Modifier.width(280.dp)) {
                HomePlatformRail(entries, selected.value, LiquidGlassSpec.of(true)) { selected.value = it }
            }
        }
        rule.waitForIdle()
        rule.mainClock.autoAdvance = false
        fun geometry(): Triple<Float, Float, Float> {
            val old = rule.onNodeWithText("全部").getUnclippedBoundsInRoot()
            val next = rule.onNodeWithText(longName).getUnclippedBoundsInRoot()
            return Triple(old.left.value, old.right.value - old.left.value, next.right.value - next.left.value)
        }
        val start = geometry()
        rule.onNodeWithText(longName).performClick()
        val frames = List(25) {
            rule.mainClock.advanceTimeByFrame()
            geometry()
        }
        val end = frames.last()
        assertTrue("长标签未按上限截断 $end", end.third in 159f..161f)
        assertTrue("收起后未恢复图标宽度 $end", abs(end.second - start.third) < 0.6f)
        assertTrue("未形成连续过渡 $frames", frames.distinct().size >= 10)
        assertTrue("动画结束后宽度或位置发生修正 $frames", frames.takeLast(4).distinct().size == 1)
        for ((left, old, next) in frames) {
            val scroll = (left - start.first) / (end.first - start.first)
            val collapse = (old - start.second) / (end.second - start.second)
            val expand = (next - start.third) / (end.third - start.third)
            assertTrue("展开、收起与滚动不同步 $scroll / $collapse / $expand",
                abs(scroll - collapse) < 0.04f && abs(scroll - expand) < 0.04f)
        }
    }

    @Test
    fun expandingLongTailStopsAtViewportEdge() {
        val longName = "末尾同样很长的名称需要截断"
        val entries = (List(6) { "平台$it" } + "一" + longName)
            .map { PlatformRailSpec(it, it, glyph = it.take(1)) }
        val selected = mutableStateOf("一")
        rule.setContent {
            Box(Modifier.width(280.dp)) {
                HomePlatformRail(entries, selected.value, LiquidGlassSpec.of(true)) { selected.value = it }
            }
        }
        rule.waitForIdle()
        rule.mainClock.autoAdvance = false
        val tail = rule.onNodeWithText(longName)
        val end = tail.getUnclippedBoundsInRoot().right.value
        assertTrue("初始末项未贴边 $end", abs(end - 276f) < 1f)
        tail.performClick()
        val frames = List(25) {
            rule.mainClock.advanceTimeByFrame()
            tail.getUnclippedBoundsInRoot()
        }
        assertEquals(longName, selected.value)
        assertTrue("长尾项的右缘出现抖动 $frames", frames.all { abs(it.right.value - end) < 1f })
        assertTrue("长尾项的展开出现反向跳动 $frames", frames.zipWithNext().all { (a, b) -> b.left.value <= a.left.value + 0.6f })
        assertTrue("尾项在结束后再次跳动 $frames", frames.takeLast(4).distinct().size == 1)
    }

    @Test
    fun manualSwipeDuringTransitionKeepsItsPosition() {
        val selected = mutableStateOf("全部")
        val entries = listOf("全部", "Music") + List(13) { "平台$it" }
        val specs = entries.map { PlatformRailSpec(it, it, glyph = it.take(1)) }
        rule.setContent {
            Box(Modifier.width(280.dp).testTag("rail")) {
                HomePlatformRail(specs, selected.value, LiquidGlassSpec.of(true)) { selected.value = it }
            }
        }
        rule.waitForIdle()
        rule.mainClock.autoAdvance = false
        val next = rule.onNodeWithText("Music")
        next.performClick()
        rule.mainClock.advanceTimeBy(96)
        rule.onNodeWithTag("rail").performTouchInput { swipeLeft(durationMillis = 350) }
        rule.mainClock.advanceTimeBy(1200)
        val afterDrag = next.getUnclippedBoundsInRoot()
        assertEquals("手动拖动不应切换平台", "Music", selected.value)
        assertTrue("手动拖动后重新对齐了自动目标 $afterDrag", afterDrag.left.value < -80f)
        assertTrue("拖动打断了展开 $afterDrag", afterDrag.right.value - afterDrag.left.value > 60f)
        rule.mainClock.advanceTimeBy(400)
        assertEquals("手动拖动后发生二次跳动", afterDrag, next.getUnclippedBoundsInRoot())
    }
}
