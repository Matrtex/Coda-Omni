// 在真实 API 35 隔离模拟器上验证 5 组本地匿名样本 1:1 账号卡深浅色展收、取消、中途反向、启停色彩联动与首页筛选闭环。
package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.homeAvatarAccount
import dev.codaomni.android.ui.components.rememberHeaderPlatformOptions
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import java.io.File

class SourceAccountDeckDeviceTest {
    @get:Rule val rule = createComposeRule()

    private fun createDemoAvatarFile(name: String, topColor: Int, bottomColor: Int): String {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = File(ctx.cacheDir, "deck-demo-avatars").apply { mkdirs() }
        val file = File(dir, "$name.png")
        val bmp = Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(0f, 0f, 128f, 128f, topColor, bottomColor, Shader.TileMode.CLAMP)
        }
        canvas.drawRect(0f, 0f, 128f, 128f, bgPaint)
        val fgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xF2FFFFFF.toInt() }
        canvas.drawCircle(64f, 50f, 20f, fgPaint)
        canvas.drawCircle(64f, 110f, 35f, fgPaint)
        file.outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bmp.recycle()
        return android.net.Uri.fromFile(file).toString()
    }

    /** 五组本地匿名样本，严格按参考图 1..5 顺序与相近色值（零商业品牌与个人资料）。 */
    private fun fiveAnonymousSamples(): List<PlatformAccountModel> {
        val avatarLeaf = createDemoAvatarFile("sample_leaf", 0xFFE6D59A.toInt(), 0xFF9C7B52.toInt())
        val avatarCoral = createDemoAvatarFile("sample_coral", 0xFF42525E.toInt(), 0xFF1E262E.toInt())
        return listOf(
            // 卡 1：未登录但已启用（青绿弥散 + 虚线头像 + 白底珊瑚勾）
            PlatformAccountModel(
                sourceId = "tide",
                pluginId = "pkg-tide",
                name = "潮汐音频",
                shortName = "潮汐",
                brandColor = "#427D59",
                glyph = "♪",
                enabled = true,
                supported = true,
                loggedIn = false,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
            ),
            // 卡 2：已登录普通会员（嫩绿金光弥散 + 细白边圆头像 + 空心白圈点 + 白底珊瑚勾）
            PlatformAccountModel(
                sourceId = "leaf",
                pluginId = "pkg-leaf",
                name = "翠羽音乐",
                shortName = "翠羽",
                brandColor = "#6BB36B",
                glyph = "翠",
                enabled = true,
                supported = true,
                loggedIn = true,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
                nickname = "星河漫游",
                membershipLabel = "非会员",
                avatarUrl = avatarLeaf,
            ),
            // 卡 3：未登录且已停用（低饱和压暗品牌青灰 + 虚线头像 + 深色圆白减号）
            PlatformAccountModel(
                sourceId = "mist",
                pluginId = "pkg-mist",
                name = "雾岛声景",
                shortName = "雾岛",
                brandColor = "#5A705E",
                glyph = "S",
                enabled = false,
                supported = true,
                loggedIn = false,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
            ),
            // 卡 4：已登录高解析会员（珊瑚红弥散 + 细白边圆头像 + 绿心白圈点 + 白底珊瑚勾）
            PlatformAccountModel(
                sourceId = "crimson",
                pluginId = "pkg-crimson",
                name = "绯红乐库",
                shortName = "绯红",
                brandColor = "#DA645E",
                glyph = "绯",
                enabled = true,
                supported = true,
                loggedIn = true,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
                nickname = "北风听雨",
                membershipLabel = "高解析 VIP",
                avatarUrl = avatarCoral,
            ),
            // 卡 5：未登录但已启用（蔚蓝弥散 + 虚线头像 + 白底珊瑚勾）
            PlatformAccountModel(
                sourceId = "cobalt",
                pluginId = "pkg-cobalt",
                name = "蔚蓝电台",
                shortName = "蔚蓝",
                brandColor = "#4B77D8",
                glyph = "K",
                enabled = true,
                supported = true,
                loggedIn = false,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
            ),
        )
    }

    private fun saveFrame(folder: File, name: String) {
        val bmp = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
            ?: rule.onRoot().captureToImage().asAndroidBitmap()
        File(folder, "$name.png").outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bmp.recycle()
    }

    private fun runDeckScenario(isLight: Boolean) {
        val tag = if (isLight) "light" else "dark"
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ArtworkCache.initialize(ctx.cacheDir)
        val outDir = File(ctx.cacheDir, "source-deck-qa/$tag").apply {
            deleteRecursively()
            mkdirs()
        }
        val preferences = BridgeApiClient().pluginEngine.preferences
        val actions = mutableListOf<String>()
        var accounts by mutableStateOf(fiveAnonymousSamples())

        rule.mainClock.autoAdvance = false
        rule.setContent {
            val spec = LiquidGlassSpec.of(isLight)
            CompositionLocalProvider(LocalMotion provides true, LocalGlassSpec provides spec) {
                CodaTheme(isLight) {
                    Column(
                        Modifier
                            .fillMaxSize()
                            .background(spec.pageCanvas)
                            .padding(horizontal = 18.dp),
                    ) {
                        ProfileSubpageHeader("音乐平台与账号", isLight, spec, {})
                        PluginHubCatalogCard(
                            hubUrlInput = "",
                            onHubUrlChange = {},
                            catalog = BootstrapCatalogModel(true),
                            installedAccounts = accounts,
                            preferences = preferences,
                            progress = null,
                            messages = emptyMap(),
                            onMove = { id, pos ->
                                actions.add("move:$id:$pos")
                                preferences.move(accounts.map { it.sourceId }, id, pos)
                                accounts = preferences.orderedAccounts(accounts)
                            },
                            onToggle = { target ->
                                actions.add("toggle:${target.sourceId}")
                                accounts = accounts.map {
                                    if (it.sourceId == target.sourceId) it.copy(enabled = !it.enabled) else it
                                }
                            },
                            onRetry = {},
                            busyPluginId = null,
                            spec = spec,
                            onRefreshDiscovery = {},
                            onConnectHub = {},
                            onResetDiscovery = {},
                            onDownloadAll = {},
                            onDownloadOne = {},
                            loginContent = { target, close ->
                                TextButton(onClick = { actions.add("login:${target.sourceId}"); close() }) {
                                    Text("确认登录")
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

        Thread.sleep(280)
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
        var seq = 0
        fun snap() = saveFrame(outDir, "f_${"%03d".format(seq++)}")

        snap()
        // 1. 触控取消不应误展开
        rule.onNodeWithText("潮汐音频").performTouchInput {
            down(center)
            moveBy(Offset(0f, 96f))
            cancel()
        }
        rule.mainClock.advanceTimeBy(48)
        rule.waitForIdle()
        rule.onNodeWithText("蔚蓝电台").assertDoesNotExist()
        snap()

        // 2. 点后卡露边展开五卡（匹配参考图 1..5 顺序与状态）
        rule.onNodeWithContentDescription("展开更多已安装音源").performClick()
        repeat(10) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.mainClock.advanceTimeBy(400)
        rule.waitForIdle()
        rule.onNodeWithText("蔚蓝电台").assertIsDisplayed()
        saveFrame(outDir, "expanded_5cards_benchmark")
        snap()

        // 3. 同一音源（蔚蓝电台，未登录且已启用）-> 停用 -> 再启用色彩与角标联动对照
        saveFrame(outDir, "cobalt_01_enabled_unlogged")
        rule.mainClock.autoAdvance = true
        rule.onNodeWithContentDescription("管理蔚蓝电台").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("启用音源").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("完成").performClick()
        rule.waitForIdle()
        saveFrame(outDir, "cobalt_02_disabled")

        rule.onNodeWithContentDescription("管理蔚蓝电台").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("启用音源").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("完成").performClick()
        rule.waitForIdle()
        saveFrame(outDir, "cobalt_03_reenabled")
        rule.mainClock.autoAdvance = false

        // 4. 中途反向：点标题收起 -> 中途 96ms 再点前卡反向展开
        rule.onNodeWithText("已安装").performClick()
        repeat(3) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.onNodeWithText("潮汐音频").performClick()
        repeat(8) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
        rule.onNodeWithText("蔚蓝电台").assertIsDisplayed()

        // 5. 设为主音源（翠羽音乐）并收起，验证新主音源置顶
        rule.onNodeWithContentDescription("管理翠羽音乐").performClick()
        rule.mainClock.advanceTimeBy(260)
        rule.waitForIdle()
        rule.onNodeWithText("设为主音源").performClick()
        rule.mainClock.advanceTimeBy(120)
        rule.waitForIdle()
        rule.onNodeWithText("完成").performClick()
        rule.mainClock.advanceTimeBy(460)
        rule.waitForIdle()
        snap()

        rule.onNodeWithText("已安装").performClick()
        repeat(10) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
        rule.onNodeWithText("翠羽音乐").assertIsDisplayed()
        rule.onNodeWithText("蔚蓝电台").assertDoesNotExist()
        snap()
        assertEquals(listOf("toggle:cobalt", "toggle:cobalt", "move:leaf:0"), actions)
    }

    @Test
    fun lightDeckContinuousFramesAndInteractions() = runDeckScenario(isLight = true)

    @Test
    fun darkDeckContinuousFramesAndInteractions() = runDeckScenario(isLight = false)

    @Test
    fun homeFilterAllToSingleToAllAndNonInteractiveAvatarOnDevice() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ArtworkCache.initialize(ctx.cacheDir)
        val outDir = File(ctx.cacheDir, "source-deck-qa/home-filter").apply {
            deleteRecursively()
            mkdirs()
        }
        val accounts = fiveAnonymousSamples()
        var selected by mutableStateOf("aggregate")
        var light by mutableStateOf(true)

        rule.setContent {
            val spec = LiquidGlassSpec.of(light)
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides true) {
                CodaTheme(light) {
                    WindowContent(emptyList(), WindowInsets(0)) {
                        Box(Modifier.fillMaxSize().background(spec.pageCanvas)) {
                            MainHeaderBar(
                                activeTab = TAB_HOME,
                                isDarkTheme = !light,
                                isLight = light,
                                onThemeButtonPositioned = {},
                                onToggleTheme = {},
                                onOpenDrawer = {},
                                collapseProgress = 0f,
                                platformOptions = rememberHeaderPlatformOptions(accounts),
                                selectedSourceId = selected,
                                onSelectSource = { selected = it },
                                homeAccount = homeAvatarAccount(accounts),
                            )
                        }
                    }
                }
            }
        }

        rule.waitForIdle()
        rule.onNodeWithContentDescription("默认头像").assertIsDisplayed().assertHasNoClickAction()
        rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()
        saveFrame(outDir, "01_light_all")

        rule.onNodeWithContentDescription("切换音乐平台：全部平台").performClick()
        rule.waitForIdle()
        saveFrame(outDir, "02_light_popover_open")

        rule.onNodeWithText("翠羽").performClick()
        rule.waitForIdle()
        assertEquals("leaf", selected)
        saveFrame(outDir, "03_light_single_leaf")

        rule.onNodeWithContentDescription("切换音乐平台：翠羽").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("全部平台").performClick()
        rule.waitForIdle()
        assertEquals("aggregate", selected)
        saveFrame(outDir, "04_light_back_to_all")

        rule.runOnIdle { light = false }
        rule.waitForIdle()
        saveFrame(outDir, "05_dark_all")
    }
}
