// 验证底板覆盖安全区、四个入口的触区与迷你播放器收放关系。
package dev.codaomni.android.ui.components

import android.view.View
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PixelMap
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.view.drawToBitmap
import androidx.test.filters.SdkSuppress
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class LiquidGlassDockTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var root: View
    private lateinit var pageSpec: LiquidGlassSpec
    private val labels = listOf("主页", "新发现", "我的", "搜索")

    private fun showDock(width: Int, height: Int, bottom: Int, side: Int, light: Boolean) {
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(1f)) {
                root = LocalView.current
                pageSpec = LiquidGlassSpec.of(light)
                var expanded by remember { mutableStateOf(true) }
                var active by remember { mutableStateOf("home") }
                Box(Modifier.size(width.dp, height.dp).background(Color.Magenta).testTag("page")) {
                    LiquidGlassDock(
                        playerExpanded = expanded,
                        activeTab = active,
                        onSelectTab = { active = it },
                        spec = pageSpec,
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

        if (expanded) {
            val capsule = rule.onNodeWithContentDescription("未在播放").fetchSemanticsNode().boundsInRoot
            val usableWidth = page.width - side * 2f
            val expectedMargin = usableWidth * 0.05f
            assertEquals(page.left + side + expectedMargin, capsule.left, 1.5f)
            assertEquals(page.right - side - expectedMargin, capsule.right, 1.5f)
            assertTrue(buttons.first().top - capsule.bottom >= 10f)
        }

        // 四角与手势区不能漏出洋红色页面；选中项和搜索两侧共用同一层玻璃。
        val bitmap = rule.runOnIdle { root.drawToBitmap().asImageBitmap() }
        val pixels = bitmap.toPixelMap()
        val y = buttons.first().center.y.toInt()
        val rows = mutableListOf(y, page.bottom.toInt() - 1)
        for (row in rows) {
            for (x in listOf(page.left.toInt(), page.center.x.toInt(), page.right.toInt() - 1)) {
                val pixel = pixels[x, row]
                assertTrue(kotlin.math.abs(pixel.red - pixel.green) < 0.15f)
            }
        }
        for (button in listOf(buttons.first(), buttons.last())) {
            val x = (button.left + 12).toInt()
            val expected = pageSpec.pageTile.getPixel(x % GRAIN_SIZE, y % GRAIN_SIZE)
            assertEquals(Color(expected), pixels[x, y])
        }
    }

    @Test
    fun brightCoverFadesToContinuousPageGrainOnThemeChange() {
        var light by mutableStateOf(false)
        var motion by mutableStateOf(true)
        rule.setContent {
            val spec = LiquidGlassSpec.of(light)
            val layer = rememberGraphicsLayer()
            val host = remember(layer) { LiquidGlassBackdropHost(layer) }
            CompositionLocalProvider(
                LocalDensity provides Density(1f),
                LocalMotion provides motion,
                LocalLiquidGlassBackdrop provides host,
            ) {
                Box(
                    Modifier.size(320.dp, 480.dp).testTag("scene").pageBackground(spec)
                        .onGloballyPositioned {
                            host.sizePx = it.size
                            host.originInRoot = it.positionInRoot()
                        }
                        .drawWithContent {
                            layer.record {
                                drawRect(Color.Magenta, Offset(40f, 280f), Size(120f, 200f))
                                drawRect(Color.White, Offset(160f, 330f), Size(120f, 150f))
                                drawRect(Color.Black, Offset(80f, 345f), Size(40f, 1f))
                            }
                            drawLayer(layer)
                            drawContent()
                        },
                ) {
                    LiquidGlassDock(
                        playerExpanded = false, activeTab = "home", onSelectTab = {}, spec = spec,
                        safeInsets = WindowInsets(bottom = 24),
                        modifier = Modifier.align(Alignment.BottomCenter),
                    ) {}
                }
            }
        }

        for (useBlur in listOf(true, false)) {
            for (isLight in listOf(false, true)) {
                rule.runOnIdle { light = isLight; motion = useBlur }
                val pixels = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
                val base = LiquidGlassSpec.of(isLight).pageCanvas
                // 过渡仅占玻璃上半部 y=334..362，胶囊上方的封面应保持原色。
                for (y in 306..333) assertEquals(Color.Magenta, pixels[145, y])
                val chroma = listOf(333, 340, 348, 356, 364).map { y ->
                    val color = pixels[145, y]
                    color.red - color.green
                }
                assertTrue("chroma=$chroma", chroma.zipWithNext().all { (a, b) -> a > b })
                assertTrue(chroma.last() < 0.02f)
                if (useBlur && android.os.Build.VERSION.SDK_INT >= 31) {
                    val stripe = pixels[95, 345]
                    assertTrue("stripe=$stripe", stripe.red - stripe.green > 0.06f)
                }
                for (y in 306..390) {
                    for (x in listOf(12, 36, 284, 310)) {
                        assertEquals(pixels[x, y - GRAIN_SIZE].red, pixels[x, y].red, 2f / 255f)
                    }
                }
                // 第二张封面从过渡带中部开始，禁止将下方亮像素提前采到上方空白处。
                for (y in 306..328) {
                    assertEquals(pixels[205, y - GRAIN_SIZE].red, pixels[205, y].red, 2f / 255f)
                }
                for (x in 50..270) {
                    val pixel = pixels[x, 380]
                    assertEquals(base.red, pixel.red, 6f / 255f)
                    assertEquals(pixels[x, 380 - GRAIN_SIZE], pixel)
                }
            }
        }
    }

    @Test
    @SdkSuppress(minSdkVersion = 33)
    fun scrollingCoversOnlyTintTheUpperHalfOfThePlayer() {
        var light by mutableStateOf(false)
        lateinit var scroll: ScrollState
        rule.setContent {
            val spec = LiquidGlassSpec.of(light)
            val layer = rememberGraphicsLayer()
            val host = remember(layer) { LiquidGlassBackdropHost(layer) }
            scroll = rememberScrollState()
            CompositionLocalProvider(
                LocalDensity provides Density(1f),
                LocalLiquidGlassBackdrop provides host,
                LocalBackdropScrollNotifier provides host::notifyChanged,
            ) {
                SyncLiquidGlassScroll(scroll)
                Box(Modifier.size(480.dp).testTag("playerScene").pageBackground(spec)) {
                    Box(
                        Modifier.size(480.dp)
                            .onGloballyPositioned {
                                host.sizePx = it.size
                                host.originInRoot = it.positionInRoot()
                            }
                            .drawWithContent {
                                layer.record { this@drawWithContent.drawContent() }
                                drawLayer(layer)
                            },
                    ) {
                        Column(Modifier.verticalScroll(scroll)) {
                            Spacer(Modifier.size(480.dp, 362.dp))
                            Spacer(Modifier.size(480.dp, 160.dp).background(Color.Magenta))
                            Spacer(Modifier.size(480.dp, 160.dp).background(Color.Cyan))
                            Spacer(Modifier.size(480.dp, 200.dp))
                        }
                    }
                    LiquidGlassDock(
                        playerExpanded = true, activeTab = "home", onSelectTab = {}, spec = spec,
                        safeInsets = WindowInsets(bottom = 24),
                        modifier = Modifier.align(Alignment.BottomCenter),
                    ) {
                        FloatingMiniPlayer(
                            song = null, artwork = null, isPlaying = false, isLight = light,
                            expanded = true, onToggleExpanded = {}, onOpenNowPlaying = {},
                            onTogglePlay = {}, onNext = {},
                        )
                    }
                }
            }
        }

        fun captureAt(offset: Int): PixelMap {
            rule.runOnIdle { scroll.dispatchRawDelta((offset - scroll.value).toFloat()) }
            return rule.onNodeWithTag("playerScene").captureToImage().toPixelMap()
        }
        for (isLight in listOf(false, true)) {
            rule.runOnIdle { light = isLight }
            val below = captureAt(0)
            val magenta = captureAt(80)
            val cyan = captureAt(240)
            val clear = captureAt(400)
            // 取文字与播控间的空白区域。比较同一像素，可排除倒角、主题色和固定颗粒的影响。
            fun delta(a: PixelMap, b: PixelMap, y: Int): Float {
                val p = a[250, y]
                val q = b[250, y]
                return maxOf(abs(p.red - q.red), abs(p.green - q.green), abs(p.blue - q.blue)) * 255
            }
            if (isLight) {
                // 1 倍密度时，上下沿各保留一行极淡的接触暗部，内部白底不应发灰。
                for (y in listOf(334, 389)) {
                    val rim = clear[250, y].red * 255
                    assertTrue("浅色轮廓 y=$y red=$rim", rim in 211f..243f)
                }
                assertTrue(clear[250, 380].red * 255 > 242)
            }
            val rows = (340..385).map { delta(magenta, cyan, it) }
            assertTrue("light=$isLight rows=$rows", rows.first() > 16f)
            assertTrue(rows[10] in 3f..rows.first())
            assertTrue(rows.zipWithNext().all { (a, b) -> abs(a - b) <= 6f })
            assertTrue(rows.drop(22).all { it <= 1f })
            for (y in 340..385) {
                assertTrue("hidden cover y=$y", delta(below, clear, y) <= 1f)
            }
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
            val expected = if (height > 0) height.toFloat() else 12f
            assertEquals(expected, clearance.fetchSemanticsNode().boundsInRoot.height, 0.5f)
        }
    }

    @Test
    fun gestureBarAndSearchStayDockedThroughPlayerTransitions() {
        showDock(width = 320, height = 480, bottom = 24, side = 0, light = false)
        checkPlate(bottom = 24, side = 0, wide = false)
        rule.onNodeWithText("主页").assertIsSelected()
        rule.onNodeWithText("搜索").performClick().assertIsSelected()
        rule.onNodeWithContentDescription("收起播放胶囊").performClick()
        val expand = rule.onNodeWithContentDescription("展开播放胶囊")
        val home = rule.onNodeWithText("主页")
        assertTrue(expand.fetchSemanticsNode().boundsInRoot.bottom <= home.fetchSemanticsNode().boundsInRoot.top)
        rule.onNodeWithContentDescription("收起播放胶囊").assertIsNotEnabled()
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
    fun landscapePlayerEmbedsAboveNavigationInsideSideInsets() {
        showDock(width = 720, height = 300, bottom = 0, side = 48, light = false)
        checkPlate(bottom = 0, side = 48, wide = true)
        val home = rule.onNodeWithText("主页").fetchSemanticsNode().boundsInRoot
        val search = rule.onNodeWithText("搜索").fetchSemanticsNode().boundsInRoot
        assertTrue(home.left >= 48f)
        assertTrue(search.right <= 720f - 48f + 0.5f)
        val collapse = rule.onNodeWithContentDescription("收起播放胶囊")
        val collapseBounds = collapse.fetchSemanticsNode().boundsInRoot
        assertTrue(collapseBounds.bottom <= home.top)
        collapse.performClick()
        val expand = rule.onNodeWithContentDescription("展开播放胶囊")
        assertTrue(expand.fetchSemanticsNode().boundsInRoot.bottom <= home.top)
        rule.onNodeWithContentDescription("收起播放胶囊").assertIsNotEnabled()
        checkPlate(bottom = 0, side = 48, wide = true, expanded = false)
    }
}
