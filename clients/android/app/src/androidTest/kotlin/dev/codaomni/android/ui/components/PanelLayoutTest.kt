// 用固定安全区、窄屏和大字号检查抽屉铺底及两类可换行操作。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.nowplaying.NowPlayingQueueOverlay
import dev.codaomni.android.ui.screens.SettingsActionRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class PanelLayoutTest {
    @get:Rule val rule = createComposeRule()

    @Test fun pressedPlatformPillsKeepFeedbackInsideRoundedEdges() {
        var clicks = 0
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(2f, 1f)) {
                Column(Modifier.testTag("pills").background(Color(0xFFC5D0DE)).padding(12.dp)) {
                    PlatformPill("登录", LiquidGlassSpec.Light) { clicks++ }
                    PlatformPill("管理", LiquidGlassSpec.Dark, accent = false) { clicks++ }
                }
            }
        }
        listOf("登录", "管理").forEach { label ->
            val pill = rule.onNodeWithText(label)
            val root = rule.onNodeWithTag("pills")
            val bounds = pill.fetchSemanticsNode().boundsInRoot.translate(-root.fetchSemanticsNode().boundsInRoot.topLeft)
            val idle = root.captureToImage().toPixelMap()
            assertTrue("触区不应缩小", bounds.height >= 96)
            pill.performTouchInput { down(center) }
            rule.mainClock.advanceTimeBy(450)
            val pressed = root.captureToImage().toPixelMap()
            // 触区四角必须保持原色，按钮外层不得绘制矩形水波纹。
            val xs = listOf(bounds.left.toInt() + 5, bounds.right.toInt() - 6)
            val ys = listOf(bounds.top.toInt() + 5, bounds.bottom.toInt() - 6)
            for (x in xs) for (y in ys) {
                assertEquals("胶囊外侧变色", idle[x, y].green, pressed[x, y].green, 0.02f)
            }
            pill.performTouchInput { up() }
            rule.waitForIdle()
        }
        assertEquals(2, clicks)
    }

    @Test fun lightMenuRespectsSafeArea() = checkDrawer(true)
    @Test fun darkMenuRespectsSafeArea() = checkDrawer(false)

    @Test fun lightLiveMenuIsolatesArtwork() = checkDrawer(true, live = true)
    @Test fun darkLiveMenuIsolatesArtwork() = checkDrawer(false, live = true)

    private fun checkDrawer(light: Boolean, live: Boolean = false) {
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f, 1.5f)) {
                val layer = rememberGraphicsLayer()
                val host = remember(layer) { LiquidGlassBackdropHost(layer) }
                val backdrop = Modifier.onGloballyPositioned {
                    host.sizePx = it.size
                    host.originInRoot = it.positionInRoot()
                }.drawBehind {
                    layer.record { drawRect(Color.Magenta) }
                    drawRect(Color.Magenta)
                }
                Box(Modifier.size(320.dp, 560.dp).then(backdrop).testTag("root")) {
                    HomeMenuHost(
                        LiquidGlassSpec.of(light), host.takeIf { live }, HomeMenu(), {},
                        safeInsets = WindowInsets(left = 10, top = 42, bottom = 30),
                    ) { open, _ -> TextButton(onClick = open) { Text("打开") } }
                }
            }
        }
        rule.onNodeWithText("打开").performClick()
        val root = rule.onNodeWithTag("root")
        val bounds = root.fetchSemanticsNode().boundsInRoot
        val close = rule.onNodeWithContentDescription("关闭菜单").fetchSemanticsNode().boundsInRoot
        assertTrue("关闭按钮未避让安全区 $close", close.top >= bounds.top + 42f + 10f)
        assertTrue("关闭触区 $close", close.height >= 48f && close.width >= 48f)
        val title = rule.onNodeWithText("目录").fetchSemanticsNode().boundsInRoot
        assertTrue("标题超出左安全区 $title", title.left >= bounds.left + 10f + 12f)
        assertTrue(title.right <= close.left)
        val pixels = root.captureToImage().toPixelMap()
        // 半屏上方保留遮罩，底部玻璃延伸至系统手势区。
        assertTrue(pixels[100, 10].green < 0.04f)
        val inside = pixels[200, pixels.height - 12]
        assertTrue("菜单未铺底 $inside", if (light) inside.green > 0.35f else inside.red < 0.75f)
        val items = listOf("音乐平台与账号", "本地音乐", "设置与关于").map {
            rule.onNodeWithText(it).performScrollTo().assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(items.all { it.height >= 48 && it.bottom <= bounds.bottom - 30 })
        rule.onNodeWithText("插件商店").performScrollTo().assertIsDisplayed()
        rule.onNodeWithContentDescription("关闭菜单").performScrollTo().performClick()
        rule.onNodeWithText("打开").assertIsDisplayed()
    }

    @Test fun lightPlayerQueueKeepsALightSurfaceOnDarkArtwork() {
        rule.setContent {
            CompositionLocalProvider(LocalGlassSpec provides LiquidGlassSpec.Light) {
                Box(Modifier.fillMaxSize().background(Color.Black).testTag("player")) {
                    NowPlayingQueueOverlay(true, emptyList(), -1, false, "列表循环", {}, {}, {}, { _, _ -> }, {}, {})
                }
            }
        }
        rule.onNodeWithText("待播队列").assertIsDisplayed()
        val pixels = rule.onNodeWithTag("player").captureToImage().toPixelMap()
        val sample = pixels[pixels.width / 3, pixels.height * 3 / 4]
        assertTrue("浅色队列底色过暗 $sample", sample.green > 0.75f)
    }

    @Test fun largeTextActionsAndValuesHaveRoom() {
        var selected = ""
        rule.setContent {
            val spec = LiquidGlassSpec.Light
            CompositionLocalProvider(LocalDensity provides Density(1f, 1.6f)) {
                Column(Modifier.width(268.dp)) {
                    SettingsActionRow("导出脱敏诊断", "保存到文件", spec, onClick = {})
                    QueueHeader("待播队列", 999, spec, "列表循环", {}, {}, CodaSfGlyph.Close, "关闭", {})
                    AuthSegmentedBar(
                        listOf("扫码/快捷", "手机号", "账号密码", "Cookie").map { AuthModeOption(it, it) },
                        "手机号", spec,
                    ) { selected = it }
                }
            }
        }
        fun bounds(text: String) = rule.onNodeWithText(text, useUnmergedTree = true).fetchSemanticsNode().boundsInRoot
        assertTrue(bounds("导出脱敏诊断").bottom <= bounds("保存到文件").top)
        assertTrue(bounds("待播队列").bottom <= bounds("列表循环").top)
        // 大字时分段器收为带勾菜单，保留完整选项和当前值。
        rule.onNodeWithText("手机号").performClick()
        rule.onNodeWithText("✓").assertIsDisplayed()
        rule.onNodeWithText("Cookie").assertIsDisplayed().performClick()
        rule.runOnIdle { assertEquals("Cookie", selected) }
    }
}
