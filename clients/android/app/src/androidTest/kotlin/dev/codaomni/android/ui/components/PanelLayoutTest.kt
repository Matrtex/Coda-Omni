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
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.ui.nowplaying.NowPlayingQueueOverlay
import dev.codaomni.android.ui.screens.SettingsActionRow
import dev.codaomni.shared.BridgeApiClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class PanelLayoutTest {
    @get:Rule val rule = createComposeRule()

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
                    AppNavigationDrawer(
                        LiquidGlassSpec.of(light), remember { BridgeApiClient() }, host.takeIf { live }, {}, {},
                        safeInsets = WindowInsets(left = 10, top = 42, bottom = 30),
                    ) { open, _ -> TextButton(onClick = open) { Text("打开") } }
                }
            }
        }
        rule.onNodeWithText("打开").performClick()
        val root = rule.onNodeWithTag("root")
        val bounds = root.fetchSemanticsNode().boundsInRoot
        val close = rule.onNodeWithContentDescription("关闭菜单").fetchSemanticsNode().boundsInRoot
        assertEquals(bounds.top + 42f + 8f, close.top, 1f)
        assertEquals(bounds.top + 42f + 8f + 24f, close.center.y, 1f)
        assertTrue("关闭触区 $close", close.height >= 48f && close.width >= 48f)
        val title = rule.onNodeWithText("Coda-Omni").fetchSemanticsNode().boundsInRoot
        assertEquals(bounds.left + 10f + 12f + 18f, title.left, 1f)
        assertTrue(title.right <= close.left)
        val pixels = root.captureToImage().toPixelMap()
        // 安全区和菜单下方只剩遮罩。品红底图在菜单内应仅有微弱的颜色变化。
        for (y in listOf(10, 360, pixels.height - 12)) {
            assertEquals(0.71f, pixels[100, y].red, 0.025f)
            assertEquals(0f, pixels[100, y].green, 0.025f)
        }
        val inside = pixels[245, 78]
        assertTrue("菜单透色过强 $inside", if (light) inside.green > 0.84f else inside.red < 0.20f)
        // 右侧到圆角前保持同色，避免出现整条灰带。
        for (x in 267..280) {
            val pixel = pixels[x, 120]
            val base = pixels[245, 120]
            assertEquals(base.red, pixel.red, 0.04f)
            assertEquals(base.green, pixel.green, 0.04f)
        }
        val items = listOf("音乐平台与账号", "本地音乐", "设置与关于").map {
            rule.onNodeWithText(it).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        }
        assertTrue(items.all { it.height >= 48 && it.bottom < bounds.bottom - 30 })
        assertTrue(items.zipWithNext().all { (a, b) -> a.bottom <= b.top })
        assertEquals(close.bottom + 1f + 6f, items.first().top, 1f)
        if (live) {
            // 独立 Compose 宿主未运行主 Activity，先初始化设置页依赖的缓存配置。
            PlayedAudioCache.initialize(InstrumentationRegistry.getInstrumentation().targetContext)
            rule.onNodeWithText("设置与关于").performClick()
            val header = rule.onNodeWithContentDescription("返回抽屉菜单")
            assertEquals(bounds.top + 42f, header.fetchSemanticsNode().boundsInRoot.top, 1f)
            val sheet = root.captureToImage().toPixelMap()
            for (y in listOf(10, sheet.height - 12)) {
                val pixel = sheet[100, y]
                assertTrue(if (light) pixel.green > 0.84f else pixel.red < 0.20f)
            }
            header.performClick()
            root.performTouchInput { swipeLeft() }
            rule.onNodeWithContentDescription("关闭菜单").assertIsNotDisplayed()
            rule.onNodeWithText("打开").performClick()
            rule.onNodeWithContentDescription("关闭菜单").assertIsDisplayed()
        }
        rule.onNodeWithContentDescription("关闭菜单").performClick()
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
        assertTrue(bounds("手机号").bottom <= bounds("Cookie").top)
        rule.onNodeWithText("Cookie").assertIsDisplayed().performClick()
        rule.runOnIdle { assertEquals("Cookie", selected) }
    }
}
