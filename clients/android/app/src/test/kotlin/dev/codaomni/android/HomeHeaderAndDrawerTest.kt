// 验证主页大标题滚动吸顶收起、顶栏液态玻璃平台快切浮层与左上角抽屉分组结构。

package dev.codaomni.android

import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.rules.ActivityScenarioRule
import dev.codaomni.android.ui.components.AppNavigationDrawer
import dev.codaomni.android.ui.components.HeaderPlatformOption
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.screens.homeHeaderCollapseProgress
import dev.codaomni.shared.BridgeApiClient
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private fun headerTestRule(): AndroidComposeTestRule<ActivityScenarioRule<ComponentActivity>, ComponentActivity> {
    val app = RuntimeEnvironment.getApplication()
    shadowOf(app.packageManager).addActivityIfNotPresent(ComponentName(app, ComponentActivity::class.java))
    return createAndroidComposeRule<ComponentActivity>()
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-mdpi")
class HomeHeaderAndDrawerTest {
    @get:Rule val rule = headerTestRule()

    @Test
    fun collapseProgressClampsSmoothlyAcrossScrollOffsets() {
        assertEquals(0f, homeHeaderCollapseProgress(0, 0, 100f), 0.001f)
        assertEquals(0.45f, homeHeaderCollapseProgress(0, 45, 100f), 0.001f)
        assertEquals(1f, homeHeaderCollapseProgress(0, 180, 100f), 0.001f)
        assertEquals(1f, homeHeaderCollapseProgress(1, 0, 100f), 0.001f)
        assertEquals(0f, homeHeaderCollapseProgress(0, 0, 0f), 0.001f)
        assertEquals(1f, homeHeaderCollapseProgress(0, 12, 0f), 0.001f)
    }

    @Test
    fun homeHeaderRevealsCompactTitleAndLiquidGlassPlatformPopoverOnScroll() {
        var collapse by mutableFloatStateOf(0f)
        var selected by mutableStateOf("aggregate")
        val options = listOf(
            HeaderPlatformOption("aggregate", "全部"),
            HeaderPlatformOption("cloud", "云音乐"),
            HeaderPlatformOption("apple", "苹果音乐"),
        )
        rule.setContent {
            val spec = LiquidGlassSpec.Light
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                WindowContent(emptyList(), WindowInsets(0)) {
                    Box(Modifier.fillMaxSize()) {
                        MainHeaderBar(
                            activeTab = TAB_HOME,
                            isDarkTheme = false,
                            isLight = true,
                            onThemeButtonPositioned = {},
                            onToggleTheme = {},
                            onOpenDrawer = {},
                            collapseProgress = collapse,
                            platformOptions = options,
                            selectedSourceId = selected,
                            onSelectSource = { selected = it },
                        )
                    }
                }
            }
        }

        // 顶部展开态下顶栏不重复展示紧凑标题和平台快切胶囊。
        rule.onNodeWithText("主页").assertDoesNotExist()
        rule.onNodeWithContentDescription("切换音乐平台：全部").assertDoesNotExist()

        // 滚动吸顶后出现紧凑标题与统一液态玻璃平台快切胶囊。
        rule.runOnIdle { collapse = 1f }
        rule.waitForIdle()
        rule.onNodeWithText("主页").assertIsDisplayed()
        rule.onNodeWithContentDescription("切换音乐平台：全部").assertIsDisplayed().performClick()
        rule.waitForIdle()

        // 展开平台浮层并切换平台。
        rule.onNodeWithText("音乐平台").assertIsDisplayed()
        rule.onNodeWithText("云音乐").assertIsDisplayed().performClick()
        rule.waitForIdle()
        assertEquals("cloud", selected)
        rule.onNodeWithContentDescription("切换音乐平台：云音乐").assertIsDisplayed()
    }

    @Test
    fun drawerDisplaysGroupedSectionsAndDynamicSummaryCounts() {
        rule.setContent {
            val spec = LiquidGlassSpec.Dark
            val bridge = remember { BridgeApiClient() }
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                WindowContent(emptyList(), WindowInsets(0)) {
                    AppNavigationDrawer(
                        spec = spec,
                        bridge = bridge,
                        backdrop = null,
                        onRefresh = {},
                        onNavigate = {},
                        safeInsets = WindowInsets(0),
                        enabledPlatformCount = 3,
                        localTrackCount = 12,
                    ) { open, _ ->
                        TextButton(onClick = open) { Text("打开") }
                    }
                }
            }
        }

        rule.onNodeWithText("打开").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("Coda-Omni").assertIsDisplayed()
        rule.onNodeWithText("纯净无损播放器").assertIsDisplayed()
        rule.onNodeWithText("音乐与曲库").assertIsDisplayed()
        rule.onNodeWithText("偏好与系统").assertIsDisplayed()
        rule.onNodeWithText("已启用 3 个音乐平台").assertIsDisplayed()
        rule.onNodeWithText("已导入 12 首曲目").assertIsDisplayed()
    }
}
