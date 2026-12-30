// 验证主页大标题滚动吸顶收起、顶栏液态玻璃平台快切浮层与唱片背面目录。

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
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.HomeLayout
import dev.codaomni.android.ui.components.*
import androidx.compose.foundation.layout.*
import androidx.compose.ui.unit.dp
import androidx.compose.ui.test.*
import dev.codaomni.android.ui.components.HomeMenuHost
import dev.codaomni.android.ui.screens.HomeShowcase
import dev.codaomni.shared.SongModel
import dev.codaomni.android.ui.components.HomeMenu

import dev.codaomni.android.ui.components.HeaderPlatformOption
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.screens.homeHeaderCollapseProgress
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipe
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.hasText
import dev.codaomni.android.ui.components.HomeLayoutChoice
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

        // 展开和吸顶时都保留标题与平台筛选，页面不再重复展示图标排。
        rule.onNodeWithText("唱片室").assertIsDisplayed()
        rule.onNodeWithContentDescription("切换音乐平台：全部").assertIsDisplayed()

        // 滚动吸顶后出现紧凑标题与统一液态玻璃平台快切胶囊。
        rule.runOnIdle { collapse = 1f }
        rule.waitForIdle()
        rule.onNodeWithText("唱片室").assertIsDisplayed()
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
    fun sourcePopoverTracksActualTriggerAcrossMenusAndLayouts() {
        var collapsed by mutableStateOf(false)
        rule.setContent {
            WindowContent(emptyList(), WindowInsets(0)) {
                HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(), {}) { open, _ ->
                    MainHeaderBar(TAB_HOME, false, true, {}, {}, onOpenDrawer = open,
                        collapseProgress = if (collapsed) 1f else 0f,
                        platformOptions = listOf(HeaderPlatformOption("aggregate", "全部平台"),
                            HeaderPlatformOption("test", "测试源")),
                        selectedSourceId = "test", onSelectSource = {})
                }
            }
        }
        fun checkAnchor() {
            rule.onNodeWithContentDescription("默认头像").assertIsDisplayed().assertHasNoClickAction()
            rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()
            rule.onNodeWithContentDescription("返回封面").assertDoesNotExist()
            val trigger = rule.onNodeWithContentDescription("切换音乐平台：测试源")
            val button = trigger.fetchSemanticsNode().boundsInRoot
            trigger.performClick()
            val panel = rule.onNode(hasScrollAction() and hasAnyDescendant(hasText("音乐平台")))
                .assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            if (button.center.x < 206f) assertEquals(button.left, panel.left, 1f)
            else assertEquals(button.right, panel.right, 1f)
            assertEquals(button.bottom + 5f, panel.top, 1f)
            rule.onNodeWithText("全部平台").performClick()
            rule.waitForIdle()
        }
        checkAnchor()
        rule.runOnIdle { collapsed = true }
        checkAnchor()
    }

    @Test
    fun directorySheetThemeToggleAndConcentricRadii() {
        val pages = mutableListOf<ProfileSubpage>()
        val origins = mutableListOf<Offset>()
        var isDark by mutableStateOf(false)
        rule.setContent {
            val spec = LiquidGlassSpec.of(!isDark)
            HomeMenuHost(
                spec, null,
                HomeMenu(
                    signedIn = 1,
                    quality = "自动最高",
                    theme = { isDark = it },
                    themeFrom = { nextDark, origin -> origins.add(origin); isDark = nextDark },
                ),
                { pages.add(it) },
            ) { open, _ ->
                HomeMenuButton(spec, open)
            }
        }
        assertEquals(20.dp, IndexRadii.GroupCard)
        assertEquals(18.dp, IndexRadii.MediumCard)
        assertEquals(14.dp, IndexRadii.SegmentTrack)
        assertEquals(3.dp, IndexRadii.SegmentInset)
        assertEquals(11.dp, IndexRadii.SegmentThumb)
        assertEquals(10.dp, concentricRadius(IndexRadii.MediumCard, 8.dp))
        assertEquals(10.dp, concentricRadius(IndexRadii.GroupCard, 10.dp))
        assertEquals(6.dp, concentricRadius(10.dp, 8.dp))

        // 其他页面目录按钮为 44dp 无底框裸图标热区，不渲染「目录 / 封面」文字。
        val orbNode = rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
        val orbBounds = orbNode.fetchSemanticsNode().boundsInRoot
        assertEquals(orbBounds.width, orbBounds.height, 1f)
        assertEquals(44f, orbBounds.width, 1f)
        rule.onNodeWithText("目录").assertDoesNotExist()
        rule.onNodeWithText("封面").assertDoesNotExist()

        orbNode.performClick()
        rule.onNodeWithContentDescription("关闭菜单").assertIsDisplayed()
        rule.onNodeWithText("封面").assertDoesNotExist()
        rule.onNodeWithText("音乐平台与插件").assertIsDisplayed()
        rule.onNodeWithText("1 已登录").assertIsDisplayed()
        rule.onNodeWithText("外观模式").assertIsDisplayed()
        rule.onNodeWithText("浅色").assertIsDisplayed()
        rule.onNodeWithText("音质与缓存").assertIsDisplayed()
        rule.onNodeWithText("自动最高").assertIsDisplayed()
        rule.onNodeWithText("听歌报告").assertIsDisplayed()
        rule.onNodeWithText("设置与关于").assertIsDisplayed()
        rule.onAllNodes(hasText("一键切", substring = true)).assertCountEquals(0)
        rule.onNodeWithText("B 面").assertDoesNotExist()
        listOf("01", "02", "03", "04", "05").forEach { rule.onNodeWithText(it).assertDoesNotExist() }

        // 点击外观模式直接复用全应用主题水波切换回调，并传入该行在根节点中的真实坐标作为扩散圆心。
        val rowBounds = rule.onNodeWithText("外观模式").fetchSemanticsNode().boundsInRoot
        rule.onNodeWithText("外观模式").performClick()
        rule.waitForIdle()
        assertEquals(true, isDark)
        assertEquals(1, origins.size)
        check(origins.single() != Offset.Unspecified && origins.single().y in rowBounds.top..rowBounds.bottom)
        rule.onNodeWithText("深色").assertIsDisplayed()
        assertEquals(emptyList<ProfileSubpage>(), pages)

        rule.onNodeWithText("外观模式").performClick()
        rule.waitForIdle()
        assertEquals(false, isDark)
        assertEquals(2, origins.size)
        rule.onNodeWithText("浅色").assertIsDisplayed()

        rule.onNodeWithText("听歌报告").performClick()
        assertEquals(listOf(ProfileSubpage.REPORT), pages)
    }

    @Test
    fun directoryQualitySlotRoutesToSettings() {
        val pages = mutableListOf<ProfileSubpage>()
        rule.setContent {
            HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(signedIn = 2, quality = "无损"), { pages.add(it) }) { open, _ ->
                HomeMenuButton(LiquidGlassSpec.Light, open)
            }
        }
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("2 已登录").assertIsDisplayed()
        rule.onNodeWithText("无损").assertIsDisplayed()
        rule.onNodeWithText("音质与缓存").performClick()
        assertEquals(listOf(ProfileSubpage.SETTINGS), pages)
    }

    @Test
    fun allLayoutsPlayTheRightQueueAndIndexWithLocalContent() {
        var layout by mutableStateOf(HomeLayout.E)
        val tracks = List(6) { SongModel("$it", title = "曲目$it") }
        val recent = listOf(SongModel("recent", title = "历史单曲"))
        val feed = AppFeedState(AndroidLocalStore(rule.activity))
        val played = mutableListOf<String>()
        rule.setContent {
            HomeShowcase(layout, feed, tracks, recent, emptyList(), emptyList(), LiquidGlassSpec.Light,
                null, null, false, onPlay = { queue, index -> played.add(queue[index].id) },
                onOpenAll = {}, onOpenAlbums = {}, onNavigate = {})
        }
        rule.onNodeWithText("曲目0").performClick()
        rule.onNodeWithText("历史单曲").performClick()
        rule.runOnIdle { layout = HomeLayout.F }
        rule.onNodeWithText("曲目4").performClick()
        rule.runOnIdle { layout = HomeLayout.G }
        rule.onNodeWithText("曲目2").performClick()
        rule.runOnIdle { assertEquals(listOf("0", "recent", "4", "2"), played) }
    }
}
