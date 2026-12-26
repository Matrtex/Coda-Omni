// 验证底板覆盖安全区、四个入口的触区与迷你播放器收放关系。
package dev.codaomni.android.ui.components

import android.view.View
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.view.drawToBitmap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class LiquidGlassDockTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var root: View
    private val labels = listOf("主页", "新发现", "我的", "搜索")

    private fun showDock(width: Int, height: Int, bottom: Int, side: Int, light: Boolean) {
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f)) {
                root = LocalView.current
                var expanded by remember { mutableStateOf(true) }
                var active by remember { mutableStateOf("home") }
                Box(Modifier.size(width.dp, height.dp).background(Color.Magenta).testTag("page")) {
                    LiquidGlassDock(
                        playerExpanded = expanded,
                        activeTab = active,
                        onSelectTab = { active = it },
                        isLight = light,
                        safeInsets = WindowInsets(left = side, right = side, bottom = bottom),
                        modifier = Modifier.align(Alignment.BottomCenter).testTag("dock"),
                    ) {
                        FloatingMiniPlayer(
                            song = null, artwork = null, isPlaying = false, isLight = light,
                            expanded = expanded, onToggleExpanded = { expanded = !expanded },
                            onOpenNowPlaying = {}, onTogglePlay = {}, onNext = {},
                        )
                    }
                }
            }
        }
    }

    private fun checkPlate(bottom: Int, side: Int, wide: Boolean, expanded: Boolean = true) {
        val page = rule.onNodeWithTag("page").fetchSemanticsNode().boundsInRoot
        val dock = rule.onNodeWithTag("dock").fetchSemanticsNode().boundsInRoot
        assertEquals(page.left, dock.left, 0.5f)
        assertEquals(page.right, dock.right, 0.5f)
        assertEquals(page.bottom, dock.bottom, 0.5f)
        val buttons = labels.map { rule.onNodeWithText(it).fetchSemanticsNode().boundsInRoot }
        buttons.zipWithNext().forEach { (a, b) -> assertTrue(a.right <= b.left) }
        buttons.forEach {
            assertTrue(it.width >= 48 && it.height >= 48)
            assertTrue(it.left >= page.left + side && it.right <= page.right - side)
            assertTrue(it.bottom <= page.bottom - bottom)
            if (!wide) assertEquals(page.bottom - bottom, it.bottom, 0.5f)
        }

        // 四角与手势区不能漏出洋红色页面；选中项和搜索两侧共用同一层玻璃。
        val bitmap = rule.runOnIdle { root.drawToBitmap().asImageBitmap() }
        val pixels = bitmap.toPixelMap()
        val y = buttons.first().center.y.toInt()
        val rows = mutableListOf(y, page.bottom.toInt() - 1)
        if (wide || expanded) rows.add(dock.top.toInt() + 4)
        for (row in rows) {
            for (x in listOf(page.left.toInt(), page.center.x.toInt(), page.right.toInt() - 1)) {
                val pixel = pixels[x, row]
                assertTrue(kotlin.math.abs(pixel.red - pixel.green) < 0.15f)
            }
        }
        val edge = pixels[page.left.toInt() + 1, y]
        for (button in listOf(buttons.first(), buttons.last())) {
            val sample = pixels[(button.left + 12).toInt(), y]
            assertEquals(edge.red, sample.red, 0.01f)
        }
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
            assertEquals(height + 12f, clearance.fetchSemanticsNode().boundsInRoot.height, 0.5f)
        }
    }

    @Test
    fun gestureBarAndSearchStayDockedThroughPlayerTransitions() {
        showDock(width = 320, height = 480, bottom = 24, side = 0, light = false)
        checkPlate(bottom = 24, side = 0, wide = false)
        rule.onNodeWithText("主页").assertIsSelected()
        rule.onNodeWithText("搜索").performClick().assertIsSelected()
        rule.onNodeWithContentDescription("收起迷你播放器").performClick()
        val expand = rule.onNodeWithContentDescription("展开迷你播放器")
        val home = rule.onNodeWithText("主页")
        assertTrue(expand.fetchSemanticsNode().boundsInRoot.bottom <= home.fetchSemanticsNode().boundsInRoot.top)
        rule.onNodeWithContentDescription("收起迷你播放器").assertDoesNotExist()
        checkPlate(bottom = 24, side = 0, wide = false, expanded = false)
        expand.performClick()
        rule.onNodeWithText("搜索").assertIsSelected()
    }

    @Test
    fun lightThreeButtonNavigationUsesOneBottomInset() {
        showDock(width = 280, height = 440, bottom = 48, side = 0, light = true)
        checkPlate(bottom = 48, side = 0, wide = false)
    }

    @Test
    fun landscapePlayerAndNavigationShareOneRowInsideSideInsets() {
        showDock(width = 720, height = 300, bottom = 0, side = 48, light = false)
        checkPlate(bottom = 0, side = 48, wide = true)
        val home = rule.onNodeWithText("主页")
        val collapse = rule.onNodeWithContentDescription("收起迷你播放器")
        assertTrue(collapse.fetchSemanticsNode().boundsInRoot.right <= home.fetchSemanticsNode().boundsInRoot.left)
        collapse.performClick()
        val expand = rule.onNodeWithContentDescription("展开迷你播放器")
        assertTrue(expand.fetchSemanticsNode().boundsInRoot.right <= home.fetchSemanticsNode().boundsInRoot.left)
        collapse.assertDoesNotExist()
        checkPlate(bottom = 0, side = 48, wide = true, expanded = false)
    }
}
