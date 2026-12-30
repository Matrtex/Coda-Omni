// 在真实 API 35 隔离模拟器上验证账号叠卡深浅色正常展收、连切、中途反向、取消及首页全部到单平台再回全部，并输出连续帧证据。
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
import androidx.compose.runtime.remember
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
        val bmp = Bitmap.createBitmap(96, 96, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            shader = LinearGradient(0f, 0f, 96f, 96f, topColor, bottomColor, Shader.TileMode.CLAMP)
        }
        canvas.drawRect(0f, 0f, 96f, 96f, bgPaint)
        val fgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xEEFFFFFF.toInt() }
        canvas.drawCircle(48f, 38f, 15f, fgPaint)
        canvas.drawCircle(48f, 82f, 26f, fgPaint)
        file.outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
        bmp.recycle()
        return android.net.Uri.fromFile(file).toString()
    }

    private fun demoAccounts(): List<PlatformAccountModel> {
        val avatarA = createDemoAvatarFile("demo_a", 0xFFFF8A7A.toInt(), 0xFFC82A3B.toInt())
        val avatarB = createDemoAvatarFile("demo_b", 0xFFA3E635.toInt(), 0xFF15803D.toInt())
        return listOf(
            PlatformAccountModel(
                sourceId = "crimson",
                pluginId = "pkg-crimson",
                name = "绯红乐库",
                shortName = "绯红",
                brandColor = "#E5484D",
                glyph = "绯",
                enabled = true,
                supported = true,
                loggedIn = true,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
                nickname = "北风听雨",
                membershipLabel = "高解析",
                avatarUrl = avatarA,
            ),
            PlatformAccountModel(
                sourceId = "emerald",
                pluginId = "pkg-emerald",
                name = "翠羽音乐",
                shortName = "翠羽",
                brandColor = "#30A46C",
                glyph = "翠",
                enabled = true,
                supported = true,
                loggedIn = true,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
                nickname = "星河漫游",
                membershipLabel = "无损畅听",
                avatarUrl = avatarB,
            ),
            PlatformAccountModel(
                sourceId = "cobalt",
                pluginId = "pkg-cobalt",
                name = "蔚蓝电台",
                shortName = "蔚蓝",
                brandColor = "#3B82F6",
                glyph = "蓝",
                enabled = true,
                supported = true,
                loggedIn = false,
                supportsQr = true,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = true,
            ),
            PlatformAccountModel(
                sourceId = "mist",
                pluginId = "pkg-mist",
                name = "雾岛音频",
                shortName = "雾岛",
                brandColor = "",
                glyph = "雾",
                enabled = true,
                supported = true,
                loggedIn = true,
                supportsQr = false,
                supportsSms = false,
                supportsCookie = false,
                hasLibrary = false,
                nickname = "松风听雪",
                avatarUrl = null,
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
        val initial = demoAccounts()
        val actions = mutableListOf<String>()
        var accounts by mutableStateOf(initial)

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
                            onToggle = { actions.add("toggle:${it.sourceId}") },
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

        // 等待本地演示头像在 IO 线程解码并抓取收起态基线帧
        Thread.sleep(250)
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
        var seq = 0
        fun snap() = saveFrame(outDir, "f_${"%03d".format(seq++)}")

        snap()
        // 1. 取消手势：按下并滑走取消不应误展开
        rule.onNodeWithText("绯红乐库").performTouchInput {
            down(center)
            moveBy(Offset(0f, 96f))
            cancel()
        }
        rule.mainClock.advanceTimeBy(48)
        rule.waitForIdle()
        rule.onNodeWithText("蔚蓝电台").assertDoesNotExist()
        snap()

        // 2. 点后卡露边展开并录制连续帧
        rule.onNodeWithContentDescription("展开更多已安装音源").performClick()
        repeat(10) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.mainClock.advanceTimeBy(400)
        rule.waitForIdle()
        rule.onNodeWithText("蔚蓝电台").assertIsDisplayed()
        rule.onNodeWithText("雾岛音频").assertIsDisplayed()
        snap()

        // 3. 中途反向：点标题收起 -> 中途 96ms 再点前卡反向展开 -> 完整收起
        rule.onNodeWithText("已安装").performClick()
        repeat(3) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.onNodeWithText("绯红乐库").performClick()
        repeat(8) {
            rule.mainClock.advanceTimeBy(32)
            rule.waitForIdle()
            snap()
        }
        rule.mainClock.advanceTimeBy(300)
        rule.waitForIdle()
        rule.onNodeWithText("雾岛音频").assertIsDisplayed()

        // 4. 连切：验证设为主音源切换及登录入口
        rule.onNodeWithText("蔚蓝电台").performClick()
        rule.mainClock.advanceTimeBy(260)
        rule.waitForIdle()
        rule.onNodeWithText("确认登录").performClick()
        rule.mainClock.advanceTimeBy(220)
        rule.waitForIdle()

        rule.onNodeWithText("翠羽音乐").performClick()
        rule.mainClock.advanceTimeBy(260)
        rule.waitForIdle()
        rule.onNodeWithText("设为主音源").performClick()
        rule.mainClock.advanceTimeBy(120)
        rule.waitForIdle()
        rule.onNodeWithText("完成").performClick()
        rule.mainClock.advanceTimeBy(500)
        rule.waitForIdle()
        snap()

        // 5. 点标题收起，验证新主音源「翠羽音乐」稳居前卡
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
        assertEquals(listOf("login:cobalt", "move:emerald:0"), actions)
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
        val accounts = demoAccounts()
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

        rule.waitUntil(timeoutMillis = 3_000) {
            runCatching {
                rule.onNodeWithContentDescription("主音源头像").assertIsDisplayed()
                true
            }.getOrDefault(false)
        }
        rule.onNodeWithContentDescription("主音源头像").assertIsDisplayed().assertHasNoClickAction()
        rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()
        saveFrame(outDir, "01_light_all")

        rule.onNodeWithContentDescription("切换音乐平台：全部平台").performClick()
        rule.waitForIdle()
        saveFrame(outDir, "02_light_popover_open")

        rule.onNodeWithText("翠羽").performClick()
        rule.waitForIdle()
        assertEquals("emerald", selected)
        saveFrame(outDir, "03_light_single_emerald")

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
