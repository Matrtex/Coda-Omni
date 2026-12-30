// 验证抽屉菜单入口（音乐平台与账号、本地音乐、设置与关于）不篡改底栏标签，返回精准恢复来源标签。

package dev.codaomni.android

import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.test.ext.junit.rules.ActivityScenarioRule
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.HomeMenuHost
import dev.codaomni.android.ui.components.HomeMenu
import dev.codaomni.android.ui.components.LiquidGlassDock
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.dockTabSelection
import dev.codaomni.android.ui.screens.ProfileSubpageHost
import dev.codaomni.shared.BridgeApiClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private fun navigationComposeRule(): AndroidComposeTestRule<ActivityScenarioRule<ComponentActivity>, ComponentActivity> {
    val app = RuntimeEnvironment.getApplication()
    shadowOf(app.packageManager).addActivityIfNotPresent(ComponentName(app, ComponentActivity::class.java))
    return createAndroidComposeRule<ComponentActivity>()
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1080dp-h1440dp-mdpi")
class DrawerNavigationTest {
    @get:Rule val rule = navigationComposeRule()

    private fun dockTab(label: String) = rule.onNode(
        hasText(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab),
    )

    private fun pressSystemBack() {
        rule.runOnUiThread { rule.activity.onBackPressedDispatcher.onBackPressed() }
        rule.waitForIdle()
    }

    private fun mountShell(initialTab: String = TAB_HOME): MainNavigationState {
        lateinit var navState: MainNavigationState
        PlayedAudioCache.initialize(RuntimeEnvironment.getApplication())
        rule.setContent {
            val context = LocalContext.current
            val bridge = remember { BridgeApiClient() }
            val feedState = remember { AppFeedState(AndroidLocalStore(context)).apply { hubCatalogInitialized = true } }
            val state = rememberMainNavigationState(initialTab = initialTab)
            navState = state
            val spec = LiquidGlassSpec.Dark

            BackHandler(enabled = !state.hasSubpage && state.activeTab != TAB_HOME) {
                state.handleBack()
            }

            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                WindowContent(emptyList(), WindowInsets(0)) {
                    HomeMenuHost(
                        spec = spec,
                        menu = HomeMenu(),
                        backdrop = null,
                        onNavigate = { destination -> state.openSubpage(destination) },
                        safeInsets = WindowInsets(0),
                    ) { openDrawer, _ ->
                        Box(Modifier.fillMaxSize()) {
                            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                Text("tab:${state.activeTab}")
                            }
                            ProfileSubpageHost(
                                bridge = bridge,
                                feedState = feedState,
                                platforms = emptyList(),
                                activeSubpage = state.activeSubpage,
                                onClose = { state.closeSubpage() },
                                bridgeUrlInput = "",
                                onBridgeUrlChange = {},
                                onConnectBridge = {},
                                plugins = emptyList(),
                                localTracks = emptyList(),
                                recentTracks = emptyList(),
                                activeSongKey = null,
                                isPlaying = false,
                                syncStatus = "",
                                isLight = false,
                                onPlayTracks = { _, _, _ -> },
                                onEnqueueNext = {},
                                onStatusMessage = {},
                                onAuthChanged = {},
                                onImportLocalAudio = {},
                                onRefreshAll = {},
                                onOrderChanged = {},
                                onPullSync = {},
                            )
                            if (!state.hasSubpage) {
                                MainHeaderBar(
                                    activeTab = state.activeTab,
                                    isDarkTheme = true,
                                    isLight = false,
                                    onThemeButtonPositioned = {},
                                    onToggleTheme = {},
                                    onOpenPlatformManager = { state.openSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                                    onOpenSettings = { state.openSubpage(ProfileSubpage.SETTINGS) },
                                    onOpenDrawer = openDrawer,
                                    modifier = Modifier.align(Alignment.TopCenter),
                                )
                            }
                            LiquidGlassDock(
                                playerExpanded = false,
                                activeTab = state.activeTab,
                                onSelectTab = state::selectTab,
                                spec = spec,
                                safeInsets = WindowInsets(0),
                                modifier = Modifier.align(Alignment.BottomCenter),
                            ) {}
                        }
                    }
                }
            }
        }
        return navState
    }

    @Test
    fun dockTintTracksSpringWithoutActivatingSkippedOrReversedTabs() {
        assertEquals(0f, dockTabSelection(2, 2, 1.5f, false), 0f)
        assertEquals(0.5f, dockTabSelection(2, 2, 1.75f, false), 0f)
        assertEquals(1f, dockTabSelection(2, 2, 2f, false), 0f)
        assertEquals(0f, dockTabSelection(1, 2, 1.75f, true), 0f)
        assertEquals(0f, dockTabSelection(1, 2, 1f, false), 0f)
        assertEquals(0f, dockTabSelection(2, 0, 1.5f, false), 0f)
        assertEquals(1f, dockTabSelection(0, 0, 0f, false), 0f)
        assertEquals(1f, dockTabSelection(1, 0, 1f, true), 0f)
    }

    @Test
    @Config(qualifiers = "w411dp-h910dp-mdpi")
    fun dockDragCancelRestoresHomeAndReleaseCommitsOnlyTheFinalTab() {
        val nav = mountShell()
        val home = dockTab("主页")
        val step = home.fetchSemanticsNode().boundsInRoot.width
        home.performTouchInput {
            down(center)
            moveTo(center + Offset(step, 0f))
            moveTo(center + Offset(2 * step, 0f))
            cancel()
        }
        home.assertIsSelected()
        assertEquals(TAB_HOME, nav.activeTab)
        home.performTouchInput {
            down(center)
            moveTo(center + Offset(2 * step, 0f))
            moveTo(center + Offset(step, 0f))
            up()
        }
        dockTab("新发现").assertIsSelected()
        assertEquals(TAB_DISCOVER, nav.activeTab)
        rule.onNodeWithText("tab:discover").assertIsDisplayed()
    }

    @Test
    fun stateMachinePreservesSourceTabAcrossDrawerDestinationsAndBack() {
        val sources = listOf(TAB_HOME, TAB_DISCOVER, TAB_SEARCH, TAB_PROFILE)
        val destinations = listOf(ProfileSubpage.PLATFORM_MANAGER, ProfileSubpage.LOCAL)

        for (source in sources) {
            for (destination in destinations) {
                val nav = MainNavigationState(initialTab = source)
                nav.openSubpage(destination)
                assertEquals(source, nav.activeTab)
                assertEquals(destination, nav.activeSubpage)
                assertTrue(nav.hasSubpage)

                assertTrue(nav.handleBack())
                assertEquals(source, nav.activeTab)
                assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
                assertFalse(nav.hasSubpage)

                if (source == TAB_HOME) {
                    assertFalse(nav.handleBack())
                    assertEquals(TAB_HOME, nav.activeTab)
                } else {
                    assertTrue(nav.handleBack())
                    assertEquals(TAB_HOME, nav.activeTab)
                }
            }
        }
    }

    @Test
    fun selectingCurrentOrOtherTabDismissesActiveSubpage() {
        val nav = MainNavigationState(initialTab = TAB_HOME)
        nav.openSubpage(ProfileSubpage.PLATFORM_MANAGER)
        nav.selectTab(TAB_HOME)
        assertEquals(TAB_HOME, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)

        nav.openSubpage(ProfileSubpage.LOCAL)
        nav.selectTab(TAB_DISCOVER)
        assertEquals(TAB_DISCOVER, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
    }

    @Test
    fun drawerPlatformManagerFromHomeKeepsHomeTabAndReturnsHomeOnSystemBack() {
        val nav = mountShell(TAB_HOME)

        dockTab("主页").assertIsSelected()
        dockTab("我的").assertIsNotSelected()

        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("音乐平台与插件").assertIsDisplayed().performClick()
        rule.waitForIdle()

        assertEquals(TAB_HOME, nav.activeTab)
        assertEquals(ProfileSubpage.PLATFORM_MANAGER, nav.activeSubpage)
        dockTab("主页").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("返回").assertIsDisplayed()

        pressSystemBack()

        assertEquals(TAB_HOME, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
        dockTab("主页").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
        rule.onNodeWithText("tab:home").assertIsDisplayed()
    }

    @Test
    fun drawerEntriesFromDiscoverAndSearchPreserveSourceTabOnBack() {
        val nav = mountShell(TAB_HOME)

        // 从「新发现」打开「音乐平台与插件」，点返回按钮回到「新发现」。
        dockTab("新发现").performClick()
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("音乐平台与插件").assertIsDisplayed().performClick()
        rule.waitForIdle()

        assertEquals(TAB_DISCOVER, nav.activeTab)
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()

        rule.onNodeWithContentDescription("返回").performClick()
        rule.waitForIdle()

        assertEquals(TAB_DISCOVER, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
        dockTab("新发现").assertIsSelected()
        rule.onNodeWithText("tab:discover").assertIsDisplayed()

        // 从「搜索」打开「听歌报告」，按系统返回回到「搜索」。
        dockTab("搜索").performClick()
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("听歌报告").assertIsDisplayed().performClick()
        rule.waitForIdle()

        assertEquals(TAB_SEARCH, nav.activeTab)
        assertEquals(ProfileSubpage.REPORT, nav.activeSubpage)
        dockTab("搜索").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithText("听歌概览").assertIsDisplayed()

        pressSystemBack()

        assertEquals(TAB_SEARCH, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
        dockTab("搜索").assertIsSelected()
        rule.onNodeWithText("tab:search").assertIsDisplayed()

        // 从「搜索」打开「设置与关于」，系统返回直接退回「搜索」。
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("设置与关于").assertIsDisplayed().performClick()
        rule.waitForIdle()

        assertEquals(TAB_SEARCH, nav.activeTab)
        dockTab("搜索").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithText("外观与播放").assertIsDisplayed()
        assertEquals(ProfileSubpage.SETTINGS, nav.activeSubpage)

        pressSystemBack()
        assertEquals(TAB_SEARCH, nav.activeTab)
        dockTab("搜索").assertIsSelected()
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
    }

    @Test
    fun tappingDockTabWhileSubpageOpenClosesSubpage() {
        val nav = mountShell(TAB_HOME)

        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("音乐平台与插件").performClick()
        rule.waitForIdle()
        assertEquals(ProfileSubpage.PLATFORM_MANAGER, nav.activeSubpage)

        dockTab("主页").performClick()
        rule.waitForIdle()
        assertEquals(TAB_HOME, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
    }

    @Test
    fun settingsFromProfileReturnsToProfileAndSaverPreservesState() {
        val nav = mountShell(TAB_PROFILE)
        dockTab("我的").assertIsSelected()

        rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()
        rule.onNodeWithContentDescription("设置与关于").assertIsDisplayed().performClick()
        rule.waitForIdle()

        assertEquals(TAB_PROFILE, nav.activeTab)
        assertEquals(ProfileSubpage.SETTINGS, nav.activeSubpage)
        dockTab("我的").assertIsSelected()

        val saved = with(MainNavigationState.Saver) {
            androidx.compose.runtime.saveable.SaverScope { true }.save(nav)
        }
        val restored = MainNavigationState.Saver.restore(saved!!)!!
        assertEquals(TAB_PROFILE, restored.activeTab)
        assertEquals(ProfileSubpage.SETTINGS, restored.activeSubpage)

        pressSystemBack()
        assertEquals(TAB_PROFILE, nav.activeTab)
        assertEquals(ProfileSubpage.NONE, nav.activeSubpage)
        dockTab("我的").assertIsSelected()
        rule.onNodeWithText("tab:plugins").assertIsDisplayed()
    }
}
