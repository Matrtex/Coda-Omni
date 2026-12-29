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
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.HomeLayout
import dev.codaomni.android.ui.components.rememberHomeLayout
import dev.codaomni.android.ui.components.HomeMenuHost
import dev.codaomni.android.ui.screens.HomeShowcase
import dev.codaomni.shared.SongModel
import dev.codaomni.android.ui.components.HomeMenu
import dev.codaomni.android.ui.components.HomeMenuPlan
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
import androidx.compose.ui.test.hasText
import dev.codaomni.android.ui.components.HomeLayoutChoice
import dev.codaomni.android.ui.components.ProfileMenuEntries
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
        var layout by mutableStateOf(HomeLayout.G)
        var plan by mutableStateOf(HomeMenuPlan.A)
        var collapsed by mutableStateOf(false)
        rule.setContent {
            WindowContent(emptyList(), WindowInsets(0)) {
                HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(plan), {}, layout = HomeLayoutChoice(layout)) { open, _ ->
                    MainHeaderBar(TAB_HOME, false, true, {}, {}, onOpenDrawer = open,
                        collapseProgress = if (collapsed) 1f else 0f,
                        platformOptions = listOf(HeaderPlatformOption("aggregate", "全部平台"),
                            HeaderPlatformOption("test", "测试源")),
                        selectedSourceId = "test", onSelectSource = {})
                }
            }
        }
        fun checkAnchor() {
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
        HomeMenuPlan.entries.forEach { menu ->
            HomeLayout.entries.forEach { design ->
                rule.runOnIdle { plan = menu; layout = design }
                checkAnchor()
            }
        }
        rule.runOnIdle { collapsed = true }
        checkAnchor()
    }

    @Test
    fun drawerDisplaysGroupedSectionsAndDynamicSummaryCounts() {
        rule.setContent {
            val spec = LiquidGlassSpec.Dark
            var plan by remember { mutableStateOf(HomeMenuPlan.A) }
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                WindowContent(emptyList(), WindowInsets(0)) {
                    HomeMenuHost(
                        spec = spec,
                        menu = HomeMenu(plan, enabled = 3, signedIn = 1, local = 12, select = { plan = it }),
                        backdrop = null,
                        onNavigate = {},
                        safeInsets = WindowInsets(0),
                    ) { open, _ ->
                        TextButton(onClick = open) { Text("打开") }
                    }
                }
            }
        }

        rule.onNodeWithText("打开").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("Coda-Omni").assertIsDisplayed()
        rule.onNodeWithText("已启用 3 个平台 · 已登录 1 个").assertIsDisplayed()
        rule.onNodeWithText("12 首").assertIsDisplayed()
        rule.onNodeWithText("B 全高侧栏").assertIsDisplayed().performClick()
        rule.onNodeWithText("我的曲库").assertIsDisplayed()
        rule.onNodeWithText("我喜欢的").assertIsDisplayed()
        rule.onNodeWithText("C 无抽屉极简").performClick()
        rule.onNodeWithContentDescription("关闭菜单").assertDoesNotExist()
    }

    @Test
    fun onlyHomeSidebarAcceptsEdgeGestureAndProfileOffersAllDestinations() {
        var edge by mutableStateOf(false)
        var plan by mutableStateOf(HomeMenuPlan.B)
        rule.setContent {
            val spec = LiquidGlassSpec.Light
            HomeMenuHost(spec, null, HomeMenu(plan, select = { plan = it }), {}, edgeEnabled = edge) { open, _ ->
                if (plan == HomeMenuPlan.C) ProfileMenuEntries(spec, {})
                else MainHeaderBar(TAB_HOME, false, true, {}, {}, onOpenDrawer = open)
            }
        }
        fun drag(x: Float) {
            rule.onRoot().performTouchInput { swipe(Offset(x, 320f), Offset(x + 140f, 320f), 240) }
        }
        drag(2f)
        rule.onNodeWithContentDescription("关闭菜单").assertDoesNotExist()
        rule.runOnIdle { edge = true }
        drag(68f)
        rule.onNodeWithContentDescription("关闭菜单").assertDoesNotExist()
        drag(2f)
        rule.onNodeWithText("B 全高侧栏").assertIsSelected()
        rule.onNodeWithText("C 无抽屉极简").performClick()
        drag(2f)
        rule.onNodeWithText("C 无抽屉极简").assertIsSelected()
        rule.onNodeWithContentDescription("关闭菜单").assertDoesNotExist()
        listOf("音乐平台与账号", "本地音乐", "设置与关于").forEach { rule.onNodeWithText(it).assertIsDisplayed() }
    }

    @Test
    fun minimalHomeKeepsFilteringWithoutAccountOrDrawer() {
        rule.setContent {
            HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(HomeMenuPlan.C), {}) { open, _ ->
                MainHeaderBar(TAB_HOME, false, true, {}, {}, onOpenDrawer = open,
                    platformOptions = listOf(HeaderPlatformOption("aggregate", "全部平台")), onSelectSource = {})
            }
        }
        rule.onNodeWithContentDescription("打开导航菜单").assertDoesNotExist()
        rule.onNodeWithContentDescription("切换音乐平台：全部平台").assertIsDisplayed()
        rule.onNodeWithText("导入本地").assertDoesNotExist()
    }

    @Test
    fun layoutChoiceClosesMenuAndPersistsIndependentlyOfDrawerPlan() {
        val store = AndroidLocalStore(rule.activity)
        store.putString(HomeMenuPlan.KEY, "B")
        store.putString(HomeLayout.KEY, "H")
        var visits = 0
        rule.setContent {
            val choice = rememberHomeLayout(store) { visits++ }
            HomeMenuHost(LiquidGlassSpec.Light, null, HomeMenu(HomeMenuPlan.B), {}, layout = choice) { open, _ ->
                TextButton(onClick = open) { Text("当前排版${choice.current.name}") }
            }
        }
        rule.onNodeWithText("当前排版G").performClick()
        rule.onNodeWithText("G 黑胶唱片室").assertIsSelected()
        rule.onNodeWithText("F 六格快选").performClick()
        rule.onNodeWithContentDescription("关闭菜单").assertDoesNotExist()
        rule.onNodeWithText("当前排版F").performClick()
        rule.onNodeWithText("G 黑胶唱片室").performClick()
        rule.onNodeWithText("当前排版G").assertIsDisplayed()
        assertEquals("G", store.getString(HomeLayout.KEY))
        assertEquals("B", store.getString(HomeMenuPlan.KEY))
        assertEquals(2, visits)
        assertEquals(HomeLayout.G, HomeLayout.from(null))
        HomeLayout.entries.forEach { assertEquals(it, HomeLayout.from(it.name)) }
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

    @Test
    fun savedChoicesRoundTripAndUnknownValuesUseSheet() {
        assertEquals(HomeMenuPlan.A, HomeMenuPlan.from(null))
        assertEquals(HomeMenuPlan.A, HomeMenuPlan.from("future"))
        HomeMenuPlan.entries.forEach { assertEquals(it, HomeMenuPlan.from(it.name)) }
    }
}
