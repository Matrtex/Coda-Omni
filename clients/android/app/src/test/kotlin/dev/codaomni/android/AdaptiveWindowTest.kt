// 离屏验证不同可用窗口、密度与折痕变化时的触区和输入连续性。
package dev.codaomni.android

import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.LiquidGlassDock
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.screens.AlbumSearchBar
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

// Release 不打包调试用的 Compose 测试 Activity，只在 Robolectric 的包管理器里注册。
internal fun adaptiveComposeRule(): androidx.compose.ui.test.junit4.ComposeContentTestRule {
    val app = RuntimeEnvironment.getApplication()
    shadowOf(app.packageManager).addActivityIfNotPresent(ComponentName(app, ComponentActivity::class.java))
    return createComposeRule()
}

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w1440dp-h1600dp-mdpi")
class AdaptiveWindowTest {
    @get:Rule val rule = adaptiveComposeRule()

    private data class Window(
        val width: Int, val height: Int, val density: Float = 1f, val font: Float = 1f,
        val folds: List<IntRect> = emptyList(),
    )

    @Test
    fun landscapeColumnsAndRailRespectInsetsAndKeyboard() {
        val phone = WindowPane(868.dp, 335.dp, WindowInsets(0))
        assertTrue(phone.useRail && phone.landscapePlayer)
        assertEquals(6, phone.playlistColumns)
        assertEquals(7, phone.copy(width = 1500.dp).playlistColumns)
        assertEquals(2, phone.copy(width = 390.dp).playlistColumns)
        assertTrue(!phone.copy(height = 207.dp).useRail)
        assertTrue(!phone.copy(windowHeight = 940.dp).landscape)
    }

    @Test
    fun cutoutAndCornersLeaveSpaceForRailAndPlayer() {
        val corners = WindowInsets(top = 18, bottom = 18)
        val safe = WindowInsets(left = 56, top = 18, right = 14, bottom = 18)
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f), LocalMotion provides false) {
                Box(Modifier.size(920.dp, 360.dp)) {
                    WindowContent(emptyList(), safe, corners) {
                        LiquidGlassDock(true, "home", {}, safeInsets = safe) {
                            Box(Modifier.fillMaxSize().testTag("player"))
                        }
                    }
                }
            }
        }
        val rail = rule.onNodeWithText("主页").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val player = rule.onNodeWithTag("player").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(rail.left >= 56 && rail.right < player.left && rail.top >= 18)
        assertTrue(player.width <= 412 && player.bottom <= 342 && player.right <= 906)
    }

    @Test
    fun multipleCutsChooseTheLargestContiguousRegion() {
        val hinge = listOf(IntRect(0, 320, 800, 340))
        assertEquals(IntRect(0, 340, 800, 720), contiguousPane(800, 720, hinge))
        assertEquals(IntRect(0, 0, 800, 320), contiguousPane(800, 720, hinge, IntRect(0, 24, 800, 440)))
        val left = IntRect(300, 0, 325, 720)
        val right = IntRect(640, 0, 652, 720)
        val table = IntRect(0, 310, 1080, 310)
        assertEquals(IntRect(652, 310, 1080, 720), contiguousPane(1080, 720, listOf(right, table, left)))
        assertEquals(IntRect(0, 0, 300, 720), contiguousPane(600, 720, listOf(left)))
        assertEquals(IntRect(0, 0, 300, 400), contiguousPane(300, 400, listOf(right)))
        assertEquals(IntRect(0, 0, 540, 720), contiguousPane(1080, 720, listOf(IntRect(540, 0, 540, 720))))
    }

    @Test
    fun foldRotateAndResizeWithSearchInProgress() {
        val windows = listOf(
            Window(320, 480, 1f, 2f), Window(360, 800, 1.5f), Window(280, 760, 2f),
            Window(704, 768), Window(768, 704), Window(412, 580, 2.5f, 1.6f),
            // 按 Apple 148588 的像素长宽比缩放，仅模拟窗口。
            Window(466, 678), Window(890, 626), Window(626, 890), Window(466, 678),
            Window(420, 560), Window(840, 560), Window(640, 640), Window(560, 420),
            Window(320, 320), Window(360, 880), Window(820, 320, 1.5f, 2f),
            Window(480, 240), Window(320, 360, 3f, 1.3f), Window(1366, 900),
            Window(800, 720, folds = listOf(IntRect(390, 0, 410, 720))),
            Window(720, 800, folds = listOf(IntRect(0, 400, 720, 400))),
            Window(360, 720), Window(720, 720), Window(1080, 720),
            Window(1080, 720, folds = listOf(IntRect(350, 0, 370, 720), IntRect(710, 0, 730, 720))),
            Window(360, 720),
        )
        var window by mutableStateOf(windows.first())
        val text = "长标题 · Search 123".repeat(5)
        rule.setContent {
            val w = window
            CompositionLocalProvider(LocalDensity provides Density(w.density, w.font), LocalMotion provides false) {
                Box(Modifier.size(w.width.dp, w.height.dp)) {
                    val safe = WindowInsets(left = 12.dp, top = 24.dp, right = 12.dp, bottom = 24.dp)
                    WindowContent(w.folds, safe) {
                        var active by remember { mutableStateOf("home") }
                        var keyword by remember { mutableStateOf("") }
                        Box(Modifier.fillMaxSize().testTag("pane")) {
                            Box(Modifier.windowInsetsPadding(safe).padding(start = LocalPane.current.railSpace)) {
                                AlbumSearchBar(keyword, false, false, LiquidGlassSpec.Dark, { keyword = it }, {}, {}, {})
                            }
                            LiquidGlassDock(false, active, { active = it }, Modifier.align(Alignment.BottomCenter),
                                safeInsets = safe) {}
                        }
                    }
                }
            }
        }
        rule.onNodeWithText("搜索").performClick()
        rule.onNode(hasSetTextAction()).performTextInput(text)
        windows.forEach { w ->
            rule.runOnIdle { window = w }
            val pane = rule.onNodeWithTag("pane").fetchSemanticsNode().boundsInRoot
            // 三折时两侧各扣除 12dp 安全区，只剩 338dp，中间的 340dp 更宽。
            val expected = when {
                w.folds.size == 2 -> IntRect(370, 0, 710, 720)
                w.folds.isEmpty() -> IntRect(0, 0, (w.width * w.density).toInt(), (w.height * w.density).toInt())
                w.width == 800 -> IntRect(0, 0, 390, 720)
                else -> IntRect(0, 0, 720, 400)
            }
            assertEquals(w.toString(), expected.left.toFloat(), pane.left, 1f)
            assertEquals(w.toString(), expected.top.toFloat(), pane.top, 1f)
            assertEquals(w.toString(), expected.right.toFloat(), pane.right, 1f)
            assertEquals(w.toString(), expected.bottom.toFloat(), pane.bottom, 1f)
            val input = rule.onNode(hasSetTextAction()).assertIsDisplayed().assertTextContains(text)
                .fetchSemanticsNode().boundsInRoot
            val tabs = listOf("主页", "新发现", "我的", "搜索").map {
                val tab = rule.onNode(androidx.compose.ui.test.hasText(it) and androidx.compose.ui.test.isSelectable())
                if (it == "搜索") tab.assertIsSelected()
                tab.assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            }
            assertTrue(w.toString(), tabs.all {
                it.width >= 48 * w.density && it.height >= 48 * w.density &&
                    it.bottom <= pane.bottom && it.left >= pane.left && it.right <= pane.right
            })
            val width = pane.width / w.density - 24
            val height = pane.height / w.density - 48
            if (width >= 480 && width > height && height >= 208) {
                assertTrue(w.toString(), tabs.all { it.right <= input.left && it.top >= pane.top + 24 * w.density })
                assertTrue(w.toString(), tabs.zipWithNext().all { (a, b) -> a.bottom <= b.top })
            } else {
                assertTrue(w.toString(), tabs.all { it.top >= input.bottom })
                assertTrue(w.toString(), tabs.zipWithNext().all { (a, b) -> a.right <= b.left })
            }
        }
    }
}
