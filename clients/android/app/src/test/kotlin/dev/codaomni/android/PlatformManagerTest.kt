// 在本机验证音源与商店分段、授权、按包进度、失败重试和音源管理交互。
package dev.codaomni.android

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.*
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
class PlatformManagerTest {
    @get:Rule val rule = adaptiveComposeRule()
    private val installed = PluginRepoEntryModel("one", "云朵音乐", version = "2.0", installedVersion = "1.0",
        description = "听歌、推荐和云端歌单", url = "https://example.org/one", installed = true, updateAvailable = true)
    private val available = PluginRepoEntryModel("two", "城市电台", version = "1.2",
        description = "发现各地的独立音乐和现场录音。", url = "https://example.org/two", sha256 = "a".repeat(64))
    private val account = PlatformAccountModel(
        "cloud", "one", "云朵音乐", "云朵", supported = true, loggedIn = false, supportsQr = true,
        supportsSms = false, supportsCookie = false, hasLibrary = true, installedVersion = "1.0",
        qualities = listOf(QualityTierOption("hi", "无损", ""), QualityTierOption("x", "受限", "", available = false)),
    )
    private val preferences = BridgeApiClient().pluginEngine.preferences
    private var catalog by mutableStateOf(BootstrapCatalogModel(true, catalogName = "示例", items = listOf(installed, available)))
    private var progress by mutableStateOf<PackageProgress?>(null)
    private var busy by mutableStateOf<String?>(null)
    private var selected: PluginRepoEntryModel? = null
    private val actions = mutableListOf<String>()

    private fun mount(accounts: List<PlatformAccountModel> = emptyList(), light: Boolean = true, font: Float = 1f) {
        rule.setContent {
            val spec = LiquidGlassSpec.of(light)
            var ordered by remember { mutableStateOf(accounts) }
            var url by remember { mutableStateOf("") }
            CompositionLocalProvider(LocalDensity provides Density(1f, font)) {
                CodaTheme(light) {
                    Column(Modifier.fillMaxSize().padding(horizontal = 18.dp)) {
                        ProfileSubpageHeader("音乐平台与账号", light, spec, {})
                        PluginHubCatalogCard(
                            url, { url = it }, catalog, ordered, preferences, progress, emptyMap(),
                            onMove = { id, pos ->
                                actions.add("move:$id:$pos")
                                preferences.move(ordered.map { it.sourceId }, id, pos)
                                ordered = preferences.orderedAccounts(accounts)
                            },
                            onToggle = { actions.add("toggle:${it.sourceId}") },
                            onRetry = { actions.add("retry") },
                            busyPluginId = busy, spec = spec,
                            onRefreshDiscovery = { actions.add("refresh") },
                            onConnectHub = { actions.add("connect:$url") },
                            onResetDiscovery = { actions.add("reset") },
                            onDownloadAll = { actions.add("all") },
                            onDownloadOne = { selected = it },
                            loginContent = { target, close ->
                                androidx.compose.material3.TextButton(onClick = { actions.add("login:${target.sourceId}"); close() }) {
                                    androidx.compose.material3.Text("确认登录")
                                }
                            },
                            onSyncLikedAccount = { actions.add("sync:${it.sourceId}") },
                            onLogoutAccount = { actions.add("logout:${it.sourceId}") },
                            onUninstallById = { id, _ -> actions.add("remove:$id") },
                            advanced = {},
                        )
                    }
                }
            }
        }
    }

    @Test
    fun installedHeadingStartsAtTheGroupInsetAndCountsSources() {
        val sources = List(10) { account.copy(sourceId = "source-$it", name = "音源 $it") }
        mount(sources)
        val title = rule.onNodeWithText("已安装").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        val count = rule.onNodeWithText("10 SOURCES").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertEquals(30f, title.left, 1f)
        assertEquals(360f, count.right, 1f)
        assertTrue(title.right <= count.left)
    }

    @Test
    fun dragAcrossSharedPackageCommitsOnceAndCancelPreservesOrder() {
        val accounts = listOf(account, account.copy(sourceId = "radio", name = "电台"),
            account.copy(sourceId = "local", name = "本地", pluginId = "three"))
        mount(accounts, light = false)
        rule.onNodeWithText("云朵音乐").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("排序").performClick()
        rule.waitForIdle()
        val first = rule.onNodeWithContentDescription("拖动排序，云朵音乐")
        val last = rule.onNodeWithContentDescription("拖动排序，本地")
        val distance = last.fetchSemanticsNode().boundsInRoot.center.y - first.fetchSemanticsNode().boundsInRoot.center.y
        first.performTouchInput { swipe(center, center + Offset(0f, distance), 350) }
        rule.waitForIdle()
        assertEquals(listOf("move:cloud:2"), actions)
        assertEquals(listOf("radio", "local", "cloud"), preferences.orderedAccounts(accounts).map { it.sourceId })
        assertTrue(first.fetchSemanticsNode().boundsInRoot.top > last.fetchSemanticsNode().boundsInRoot.top)
        first.performTouchInput {
            down(center)
            moveBy(Offset(0f, -distance))
            cancel()
        }
        rule.waitForIdle()
        assertEquals(listOf("move:cloud:2"), actions)
        first.performTouchInput { swipe(center, center - Offset(0f, distance), 350) }
        rule.waitForIdle()
        assertEquals(listOf("move:cloud:2", "move:cloud:0"), actions)
        assertEquals(accounts, preferences.orderedAccounts(accounts))
    }

    @Test
    fun packageWithoutAnAccountAndBusyRowsCannotBeDragged() {
        val first = account.copy(pluginId = "two")
        val second = first.copy(sourceId = "radio", name = "电台")
        busy = "__refresh__"
        mount(listOf(first, second))
        rule.onNodeWithText("云朵音乐").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("排序").performClick()
        rule.waitForIdle()
        rule.onAllNodes(hasContentDescription("拖动排序", substring = true)).assertCountEquals(0)
        rule.runOnIdle { busy = null }
        rule.onAllNodes(hasContentDescription("拖动排序", substring = true)).assertCountEquals(2)
        rule.onNodeWithContentDescription("拖动排序，电台").performTouchInput {
            swipe(center, center + Offset(0f, 140f), 250)
        }
        rule.waitForIdle()
        assertTrue(actions.isEmpty())
    }

    @Test
    fun unequalRowsShiftAtHalfHeightAndClampAtBothEnds() {
        val drag = SourceDrag(intArrayOf(92, 70, 120))
        drag.begin(1)
        assertFalse(drag.move(59f))
        assertTrue(drag.scrollSpeed(0, 210, 35f) > 0f)
        assertTrue(drag.move(1f))
        assertEquals(-70f, drag.displacement(2))
        assertEquals(-60f, drag.releaseOffset())
        assertTrue(drag.move(-300f))
        assertEquals(-92f, drag.offset)
        assertEquals(0f, drag.scrollSpeed(0, 210, 35f))
        assertEquals(70f, drag.displacement(0))
        assertEquals(0f, drag.releaseOffset())
        assertEquals(0, drag.finish())
        drag.begin(2)
        assertFalse(drag.move(360f))
        assertNull(drag.finish())
    }

    @Test
    fun searchAndConsentPassTheOriginalPackageOnlyAfterConfirmation() {
        mount()
        rule.onNodeWithText("我的音源").assertIsSelected()
        rule.onNodeWithText("城市电台").assertDoesNotExist()
        rule.onNodeWithText("插件商店").performClick()
        rule.onNodeWithText("插件商店").assertIsSelected()
        rule.onNodeWithContentDescription("搜索插件").performTextInput("现场")
        rule.onNodeWithText("云朵音乐").assertDoesNotExist()
        rule.onNodeWithText("v1.2").assertIsDisplayed()
        rule.onNodeWithText("获取").performClick()
        rule.onNodeWithText("取消").performClick()
        assertNull(selected)
        rule.onNodeWithText("获取").performClick()
        rule.onNodeWithText("同意并下载").performClick()
        assertSame(available, selected)
        rule.onNodeWithContentDescription("清空搜索").performClick()
        rule.onNodeWithText("全部下载与更新").performClick()
        rule.onNodeWithText("同意并下载").performClick()
        assertEquals(listOf("all"), actions)
    }

    @Test
    fun batchProgressIsScopedAndSingleRetryUsesCurrentEntry() {
        catalog = catalog.copy(disclaimerAccepted = true)
        busy = "__all__"
        progress = PackageProgress(available.name, 1, 2, emptyList(), 0.42f)
        mount(light = false)
        rule.onNodeWithText("插件商店").performClick()
        rule.onNodeWithText("42%").assertIsDisplayed()
        rule.onNodeWithText("更新").assertIsNotEnabled()
        rule.runOnIdle {
            busy = null
            progress = PackageProgress("", 1, 2, listOf(available.copy(url = "https://example.org/old")))
        }
        rule.onNodeWithText("重试").performClick()
        assertSame(available, selected)
        rule.runOnIdle { progress = PackageProgress("", 0, 2, listOf(installed, available)) }
        rule.onNodeWithText("重试失败项 (2)").performClick()
        assertEquals(listOf("retry"), actions)
    }

    @Test
    fun sharedPackageHasOneUpdateAndPerSourceLoginQualityAndRemoval() {
        val second = account.copy(sourceId = "second", name = "云朵电台")
        catalog = catalog.copy(disclaimerAccepted = true)
        mount(listOf(account, second), light = false)
        rule.onNodeWithText("2 SOURCES").assertIsDisplayed()
        rule.onNodeWithText("云朵音乐").performClick()
        rule.waitForIdle()
        rule.onNodeWithContentDescription("管理云朵音乐").performClick()
        rule.onNodeWithText("更新").performClick()
        assertSame(installed, selected)
        rule.onNodeWithText("云朵电台").performClick()
        rule.onNodeWithText("确认登录").performClick()
        rule.onNodeWithContentDescription("管理云朵电台").performClick()
        rule.onNodeWithText("上移").assertDoesNotExist()
        rule.onNodeWithText("下移").assertDoesNotExist()
        rule.onNodeWithText("设为主音源").performClick()
        rule.onNodeWithText("优先音质").performClick()
        rule.onNodeWithText("受限").assertIsNotEnabled()
        rule.onNodeWithText("无损").performClick()
        rule.onNodeWithText("无损").assertIsDisplayed()
        assertEquals("hi", preferences.quality("second"))
        assertEquals("", preferences.quality("cloud"))
        rule.onNodeWithText("卸载整包").performClick()
        assertEquals(listOf("login:second", "move:second:0"), actions)
        rule.onNodeWithText("卸载").performClick()
        assertEquals("remove:one", actions.last())
    }

    @Test
    fun emptyInstallDefaultsToStoreAndCustomSourceSurvivesDiscoveryFailure() {
        catalog = catalog.copy(items = emptyList(), discoveryMode = "custom").failed("离线")
        mount(font = 1.6f)
        rule.onNodeWithText("插件商店").assertIsSelected()
        rule.onNodeWithText("重试刷新").performClick()
        rule.onNodeWithText("自定义源", substring = true).performClick()
        rule.onNodeWithText("恢复社区自动发现").performClick()
        rule.onNodeWithText("我的音源").performClick()
        rule.onNodeWithText("浏览插件商店").performClick()
        rule.onNodeWithText("插件商店").assertIsSelected()
        assertEquals(listOf("refresh", "reset"), actions)
    }

    @Test
    fun customLinkAndDisabledSourceStayAccessible() {
        catalog = catalog.copy(items = listOf(available))
        mount(listOf(account.copy(enabled = false)))
        rule.onNode(hasStateDescription("已停用")).assertIsDisplayed()
        rule.onNodeWithText("未登录").assertIsDisplayed()
        rule.onNodeWithText("云朵音乐").performClick()
        rule.onNodeWithText("启用音源").performClick()
        rule.onNodeWithText("完成").performClick()
        rule.onNodeWithText("插件商店").performClick()
        rule.onNodeWithText("社区源").performClick()
        rule.onNodeWithText("应用").assertIsNotEnabled()
        val link = "codaomni://hub?url=https://example.org/catalog.json"
        rule.onNodeWithContentDescription("catalog.json 或 codaomni://hub").performTextInput(link)
        rule.onNodeWithText("应用").performClick()
        assertEquals(listOf("toggle:cloud", "connect:$link"), actions)
    }

    @Test
    fun loggedInAccountKeepsSyncAndLogoutAndShowsNoSecondDownload() {
        catalog = catalog.copy(items = listOf(installed.copy(updateAvailable = false)))
        mount(listOf(account.copy(loggedIn = true, nickname = "晨星")))
        rule.onNodeWithText("晨星", substring = true).assertIsDisplayed()
        rule.onNodeWithText("云朵音乐").performClick()
        rule.onNodeWithText("立即同步").performClick()
        rule.onNodeWithText("云朵音乐").performClick()
        rule.onNodeWithText("退出登录").performClick()
        rule.onNodeWithText("取消").performClick()
        assertEquals(listOf("sync:cloud"), actions)
        rule.onNodeWithText("退出登录").performClick()
        rule.onNodeWithText("退出").performClick()
        rule.onNodeWithText("插件商店").performClick()
        rule.onAllNodesWithText("已安装")[0].assertIsDisplayed()
        rule.onNodeWithText("获取").assertDoesNotExist()
        assertEquals(listOf("sync:cloud", "logout:cloud"), actions)
    }

    @Test
    fun sourceSheetAlignsAllTextBaselinesAcrossLoggedOutAndLoggedInStates() {
        val secondary = account.copy(sourceId = "second", name = "苹果音乐", loginButtonLabel = "登录 苹果音乐")
        val loggedIn = account.copy(sourceId = "cloud", name = "云朵音乐", loggedIn = true, nickname = "晨星")
        catalog = catalog.copy(items = listOf(installed.copy(updateAvailable = false)))
        mount(listOf(loggedIn, secondary), light = true)
        rule.onNodeWithText("云朵音乐").performClick()
        rule.waitForIdle()

        // 未登录态：启用音源、优先音质、设为主音源、登录主按钮、卸载整包及底注全部共享同一左基准线。
        rule.onNodeWithContentDescription("管理苹果音乐").performClick()
        rule.waitForIdle()
        val unloggedLabels = listOf("启用音源", "优先音质", "设为主音源", "登录 苹果音乐", "卸载整包", "同时移除此插件提供的所有音源。")
        val unloggedBaseline = rule.onNodeWithText(unloggedLabels.first(), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot.left
        unloggedLabels.forEach { label ->
            val node = rule.onNodeWithText(label, useUnmergedTree = true)
            val left = node.fetchSemanticsNode().boundsInRoot.left
            assertEquals("未登录 Sheet 文本未左对齐: $label", unloggedBaseline, left, 1f)
        }
        rule.onNodeWithText("完成").performClick()
        rule.waitForIdle()

        // 已登录态：启用音源、优先音质、同步资料库、退出登录、卸载整包及底注全部共享同一左基准线。
        rule.onNodeWithText("云朵音乐").performClick()
        rule.waitForIdle()
        val loggedInLabels = listOf("启用音源", "优先音质", "同步资料库", "退出登录", "卸载整包", "同时移除此插件提供的所有音源。")
        val loggedInBaseline = rule.onNodeWithText(loggedInLabels.first(), useUnmergedTree = true).fetchSemanticsNode().boundsInRoot.left
        loggedInLabels.forEach { label ->
            val node = rule.onNodeWithText(label, useUnmergedTree = true)
            val left = node.fetchSemanticsNode().boundsInRoot.left
            assertEquals("已登录 Sheet 文本未左对齐: $label", loggedInBaseline, left, 1f)
        }
    }
}
