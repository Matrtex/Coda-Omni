// 验证满高轮廓不退化为普通圆角、点色限于小面积前景，并覆盖无动效开关的触控语义。
package dev.codaomni.android.ui.components

import androidx.compose.runtime.*
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import dev.codaomni.android.adaptiveComposeRule
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class FolioControlsTest {
    @get:Rule val rule = adaptiveComposeRule()

    @Test
    fun capsulePreservesBoundsInBothOrientations() {
        for (size in listOf(Size(220f, 48f), Size(48f, 220f), Size(48f, 48f))) {
            val outline = IosSquircleShape(99.dp).createOutline(size, LayoutDirection.Ltr, Density(1f))
            assertTrue(outline is Outline.Generic)
            assertEquals(size, outline.bounds.size)
            assertTrue(size.toString(), (outline as Outline.Generic).path.isConvex)
        }
    }

    @Test
    fun reducedMotionKeepsFullSwitchAndTabTargets() {
        val spec = LiquidGlassSpec.Dark
        assertEquals(Color(0xFFD9F65C), spec.spark)
        assertEquals(Color(0xFFD3EF46), LiquidGlassSpec.Light.spark)
        for (theme in listOf(spec, LiquidGlassSpec.Light)) {
            assertFalse(theme.spark in listOf(theme.primaryCtaBg, theme.activePillBg, theme.pageCanvas, theme.foregroundInk))
        }
        rule.setContent {
            var active by remember { mutableStateOf(0) }
            var enabled by remember { mutableStateOf(false) }
            CompositionLocalProvider(LocalMotion provides false) {
                androidx.compose.foundation.layout.Column {
                    FolioSegments(listOf("音源", "商店"), active, spec) { active = it }
                    FolioSwitchRow("启用", enabled, spec) { enabled = it }
                }
            }
        }
        rule.onNodeWithText("音源").assertIsSelected()
        rule.onNodeWithText("商店").assertHeightIsAtLeast(48.dp).performClick().assertIsSelected()
        rule.onNodeWithText("音源").assertIsNotSelected()
        rule.onNodeWithText("启用").assertHeightIsAtLeast(48.dp).assertIsOff().performClick().assertIsOn()
    }
}
