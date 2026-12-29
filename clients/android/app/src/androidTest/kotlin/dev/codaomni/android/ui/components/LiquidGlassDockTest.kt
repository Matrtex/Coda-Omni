// 验证 iOS 27 悬浮液态玻璃底栏触区、下滑合并三球态及右滑收球锁定不合并约束。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class LiquidGlassDockTest {
    @get:Rule val rule = createComposeRule()

    private val labels = listOf("主页", "新发现", "我的", "搜索")

    private fun showDock(width: Int, height: Int, bottom: Int, side: Int, light: Boolean, initialMerged: Boolean = false) {
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f)) {
                val spec = LiquidGlassSpec.of(light)
                var expanded by remember { mutableStateOf(true) }
                var merged by remember { mutableStateOf(initialMerged) }
                var active by remember { mutableStateOf("home") }
                Box(Modifier.size(width.dp, height.dp).background(spec.pageCanvas).testTag("page")) {
                    LiquidGlassDock(
                        playerExpanded = expanded,
                        dockMerged = merged,
                        onExpandDockNav = { merged = false },
                        activeTab = active,
                        onSelectTab = { active = it },
                        spec = spec,
                        safeInsets = WindowInsets(left = side, right = side, bottom = bottom),
                        modifier = Modifier.align(Alignment.BottomCenter).testTag("dock"),
                    ) {
                        FloatingMiniPlayer(
                            song = null, artwork = null, isPlaying = false, isLight = light,
                            expanded = expanded,
                            onToggleExpanded = {
                                expanded = !expanded
                                if (!expanded) merged = false
                            },
                            onOpenNowPlaying = {}, onTogglePlay = {}, onNext = {},
                        )
                    }
                }
            }
        }
    }

    @Test
    fun expandedDockSeparatesPlayerCapsuleAboveNavigationAndSearchOrb() {
        showDock(width = 360, height = 640, bottom = 24, side = 0, light = false)
        val page = rule.onNodeWithTag("page").fetchSemanticsNode().boundsInRoot
        val buttons = labels.map { rule.onNodeWithText(it).fetchSemanticsNode().boundsInRoot }
        buttons.zipWithNext().forEach { (a, b) -> assertTrue(a.right <= b.left) }
        buttons.forEach {
            assertTrue(it.left >= page.left && it.right <= page.right)
            assertTrue(it.bottom <= page.bottom - 24f)
        }
        val capsule = rule.onNodeWithContentDescription("未在播放").fetchSemanticsNode().boundsInRoot
        assertTrue(buttons.first().top >= capsule.bottom)
        rule.onNodeWithText("主页").assertIsSelected()
        rule.onNodeWithText("搜索").performClick().assertIsSelected()
    }

    @Test
    fun mergedDockCollapsesNavToLeftOrbAndExpandsOnTap() {
        showDock(width = 360, height = 640, bottom = 24, side = 0, light = true, initialMerged = true)
        val navOrb = rule.onNodeWithContentDescription("展开导航栏").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val player = rule.onNodeWithContentDescription("未在播放").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(navOrb.right <= player.left + 2f)
        rule.onNodeWithContentDescription("展开导航栏").performClick()
        rule.onNodeWithText("主页").assertIsDisplayed()
        rule.onNodeWithText("新发现").assertIsDisplayed()
    }

    @Test
    fun collapsedMiniPlayerNeverMergesIntoNavigationRow() {
        showDock(width = 360, height = 640, bottom = 24, side = 0, light = false, initialMerged = false)
        rule.onNodeWithContentDescription("收起播放胶囊").performClick()
        rule.onNodeWithContentDescription("展开播放胶囊").assertIsDisplayed()
        rule.onNodeWithText("主页").assertIsDisplayed()
        rule.onNodeWithText("搜索").assertIsDisplayed()
    }

    @Test
    fun listClearanceFollowsDockSizeAndResetsWhenKeyboardHidesDock() {
        var dockHeight by mutableStateOf(142.dp)
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f), LocalPageDockHeight provides dockHeight) {
                val bottom = rememberPageScrollPadding().calculateBottomPadding()
                Box(Modifier.size(width = 1.dp, height = bottom).testTag("clearance"))
            }
        }
        val clearance = rule.onNodeWithTag("clearance")
        for (height in listOf(142, 64, 0, 166)) {
            rule.runOnIdle { dockHeight = height.dp }
            val expected = if (height > 0) height.toFloat() else 12f
            assertEquals(expected, clearance.fetchSemanticsNode().boundsInRoot.height, 0.5f)
        }
    }
}
