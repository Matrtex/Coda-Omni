// 验证 Android 账号叠卡物理几何、可中断反向动量、主音源置顶、展收/取消交互、通用色回退与筛选独立性。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.CodaTheme
import dev.codaomni.android.ui.components.DECK_COLLAPSE_OMEGA
import dev.codaomni.android.ui.components.DECK_COLLAPSE_ZETA
import dev.codaomni.android.ui.components.DECK_EXPAND_OMEGA
import dev.codaomni.android.ui.components.DECK_EXPAND_ZETA
import dev.codaomni.android.ui.components.InstalledSource
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.MainHeaderBar
import dev.codaomni.android.ui.components.PluginHubCatalogCard
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.SourceDeckAnimator
import dev.codaomni.android.ui.components.buildSourceDeckFieldPalette
import dev.codaomni.android.ui.components.hasTransparentBitmapCorners
import dev.codaomni.android.ui.components.homeAvatarAccount
import dev.codaomni.android.ui.components.isMonochromeAlphaGlyph
import dev.codaomni.android.ui.components.mapDeckTargetToSourceIndex
import dev.codaomni.android.ui.components.orderDeckSourcesPrimaryFirst
import dev.codaomni.android.ui.components.rememberHeaderPlatformOptions
import dev.codaomni.android.ui.components.resolveGenericBrandColor
import dev.codaomni.android.ui.components.stackedDeckSlotGeometry
import dev.codaomni.android.ui.screens.PlatformsScreen
import dev.codaomni.android.ui.screens.ProfileDeckHostCallbacks
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w390dp-h844dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SourceAccountDeckTest {
    @get:Rule val rule = adaptiveComposeRule()

    private val primarySource = PlatformAccountModel(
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
    )

    private val secondarySource = PlatformAccountModel(
        sourceId = "emerald",
        pluginId = "pkg-emerald",
        name = "翠羽音乐",
        shortName = "翠羽",
        brandColor = "#30A46C",
        glyph = "翠",
        enabled = true,
        supported = true,
        loggedIn = false,
        supportsQr = true,
        supportsSms = false,
        supportsCookie = false,
        hasLibrary = true,
    )

    private val fallbackSource = PlatformAccountModel(
        sourceId = "neutral",
        pluginId = "pkg-neutral",
        name = "雾岛电台",
        shortName = "雾岛",
        brandColor = "invalid-hex",
        glyph = "雾",
        enabled = true,
        supported = true,
        loggedIn = true,
        supportsQr = false,
        supportsSms = false,
        supportsCookie = false,
        hasLibrary = false,
        nickname = "星河漫游",
        avatarUrl = null,
    )

    @Test
    fun stackedGeometryMatchesEasyTodo44ReferenceScalingAndTopCenterAnchor() {
        val h = 68f
        val gap = 8f
        val k = h / 44f
        val g0 = stackedDeckSlotGeometry(0, h, gap)
        val g1 = stackedDeckSlotGeometry(1, h, gap)
        val g2 = stackedDeckSlotGeometry(2, h, gap)
        val g3 = stackedDeckSlotGeometry(3, h, gap)

        assertEquals(1.0f, g0.scale, 0.0001f)
        assertEquals(0.945f, g1.scale, 0.0001f)
        assertEquals(0.89f, g2.scale, 0.0001f)
        assertEquals(0.85f, g3.scale, 0.0001f)

        assertEquals(h, g0.visualBottom, 0.01f)
        assertEquals(h + 8f * k, g1.visualBottom, 0.01f)
        assertEquals(h + 15f * k, g2.visualBottom, 0.01f)

        // 顶中锚：visualTop + h * scale == visualBottom
        assertEquals(g1.visualBottom, g1.visualTop + h * g1.scale, 0.01f)
        assertEquals(g2.visualBottom, g2.visualTop + h * g2.scale, 0.01f)

        // 仅前卡内容可见，后卡露边不露字
        assertEquals(1.0f, g0.contentOpacity, 0.0001f)
        assertEquals(0.0f, g1.contentOpacity, 0.0001f)
        assertEquals(0.0f, g2.contentOpacity, 0.0001f)
        assertEquals(0.0f, g3.opacity, 0.0001f)
    }

    @Test
    fun springReversalConservesPositionAndVelocityAndStopsWhenSettled() {
        assertEquals(16.5f, DECK_EXPAND_OMEGA, 0.0001f)
        assertEquals(0.92f, DECK_EXPAND_ZETA, 0.0001f)
        assertEquals(18.5f, DECK_COLLAPSE_OMEGA, 0.0001f)
        assertEquals(1.0f, DECK_COLLAPSE_ZETA, 0.0001f)

        val animator = SourceDeckAnimator()
        animator.snap(targetExpanded = false, count = 3, cardHeightPx = 68f, cardGapPx = 8f)
        assertFalse(animator.active)

        animator.transition(targetExpanded = true, count = 3, cardHeightPx = 68f, cardGapPx = 8f)
        assertTrue(animator.active)
        repeat(8) { animator.tick(1f / 60f) }

        val midPos = animator.cardAt(1)!!.y.value
        val midVel = animator.cardAt(1)!!.y.velocity
        assertTrue("展开中段应有正向运动速度: $midVel", midVel > 5f)

        // 中途反向收起：严格保留当前位置与速度，不瞬移归零
        animator.transition(targetExpanded = false, count = 3, cardHeightPx = 68f, cardGapPx = 8f)
        assertEquals(midPos, animator.cardAt(1)!!.y.value, 0.0001f)
        assertEquals(midVel, animator.cardAt(1)!!.y.velocity, 0.0001f)

        var ticks = 0
        while (animator.active && ticks < 240) {
            animator.tick(1f / 60f)
            ticks++
        }
        assertFalse("弹簧收起后应停止刷新循环", animator.active)
        assertEquals(stackedDeckSlotGeometry(1, 68f, 8f).translateY, animator.cardAt(1)!!.y.value, 0.2f)
    }

    @Test
    fun primarySourcePinsToTopAndGenericColorsFallBackSafely() {
        val disabledFirst = primarySource.copy(enabled = false)
        val raw = listOf(
            InstalledSource(disabledFirst, null),
            InstalledSource(secondarySource, null),
            InstalledSource(fallbackSource, null),
        )
        val (ordered, primaryIdx) = orderDeckSourcesPrimaryFirst(raw)
        assertEquals(0, primaryIdx)
        assertEquals("emerald", ordered[0].account?.sourceId)
        assertEquals("crimson", ordered[1].account?.sourceId)
        assertEquals("neutral", ordered[2].account?.sourceId)
        assertEquals(0, mapDeckTargetToSourceIndex(raw, ordered, "neutral", 0))

        assertEquals(Color(0xFFE5484D), resolveGenericBrandColor("#E5484D", isLight = true))
        assertEquals(Color(0xFF5D7285), resolveGenericBrandColor("invalid-hex", isLight = true))
        assertEquals(Color(0xFF5B6D7E), resolveGenericBrandColor(null, isLight = false))

        // 验证停用态仅压低背景饱和度与明度并保留品牌色相差异（绝不退化为同一中性灰）
        val blueEnabled = buildSourceDeckFieldPalette(Color(0xFF4B77D8), enabled = true)
        val blueDisabled = buildSourceDeckFieldPalette(Color(0xFF4B77D8), enabled = false)
        val redDisabled = buildSourceDeckFieldPalette(Color(0xFFDA645E), enabled = false)
        assertTrue("启用态左亮光斑应高于暗部深谷", blueEnabled.leftGlow.blue > blueEnabled.deepPocket.blue)
        val valley = blueEnabled.deepPocket
        assertTrue("蓝色暗部仍应保留色相与对比", valley.blue - valley.red > 0.54f)
        assertTrue("右上光斑应比暗部更鲜亮", blueEnabled.topRightBloom.blue > valley.blue)
        assertTrue("蓝色停用态应保留蓝色通道主导", blueDisabled.baseMid.blue > blueDisabled.baseMid.red)
        assertTrue("红色停用态应保留红色通道主导", redDisabled.baseMid.red > redDisabled.baseMid.blue)
        assertTrue("停用态明度与饱和度应低于启用态", blueDisabled.baseMid.blue < blueEnabled.baseMid.blue)
    }

    @Test
    fun mySourcesSubpageStaysExpandedWithoutCollapseButton() {
        val preferences = BridgeApiClient().pluginEngine.preferences
        val actions = mutableListOf<String>()
        var accounts by mutableStateOf(listOf(primarySource.copy(enabled = false), secondarySource, fallbackSource))

        rule.setContent {
            val spec = LiquidGlassSpec.of(true)
            CompositionLocalProvider(LocalMotion provides false) {
                CodaTheme(true) {
                    Column(Modifier.fillMaxSize().padding(horizontal = 18.dp)) {
                        ProfileSubpageHeader("音乐平台与账号", true, spec, {})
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

        // 「我的音源」二级管理页默认常驻展开，不显示「收起」，仅保留「已安装」、「排序」与数量统计
        rule.onNodeWithText("全部音源").assertDoesNotExist()
        rule.onNodeWithText("收起").assertDoesNotExist()
        rule.onNodeWithText("已安装").assertIsDisplayed().assertHasNoClickAction()
        rule.onNodeWithText("排序").assertIsDisplayed()
        rule.onNodeWithText("3 SOURCES").assertIsDisplayed()
        rule.onNodeWithText("翠羽音乐").assertIsDisplayed()
        rule.onNodeWithText("雾岛电台").assertIsDisplayed()
        rule.onNodeWithText("绯红乐库").assertIsDisplayed()

        // 直接执行登录与设为主音源
        rule.onNodeWithText("翠羽音乐").performClick()
        rule.onNodeWithText("确认登录").performClick()
        rule.onNodeWithText("雾岛电台").performClick()
        rule.onNodeWithText("设为主音源").performClick()
        assertEquals(listOf("login:emerald", "move:neutral:0"), actions)
    }

    @Test
    fun profileDeckShowsBottomCollapseOnlyWhenExpandedAndNotReordering() {
        val preferences = BridgeApiClient().pluginEngine.preferences
        val accounts = listOf(primarySource.copy(enabled = false), secondarySource, fallbackSource)
        val listState = LazyListState()

        rule.setContent {
            val context = LocalContext.current
            val feedState = remember { AppFeedState(AndroidLocalStore(context)) }
            CompositionLocalProvider(LocalMotion provides false) {
                CodaTheme(true) {
                    PlatformsScreen(
                        feedState = feedState,
                        initialPlatforms = accounts,
                        listState = listState,
                        onOpenSubpage = {},
                        localTracks = emptyList(),
                        recentTracks = emptyList(),
                        activePlaylistKey = null,
                        isPlaying = false,
                        loggedInAccount = primarySource,
                        headerAvatarBmp = null,
                        isLight = true,
                        onRefreshAll = {},
                        deckCallbacks = ProfileDeckHostCallbacks(
                            preferences = preferences,
                            busyPluginId = null,
                            messages = emptyMap(),
                            onMove = { _, _ -> },
                            onToggle = {},
                            loginContent = { _, close -> close() },
                            onSync = {},
                            onLogout = {},
                            onUninstall = { _, _ -> },
                        ),
                    )
                }
            }
        }

        // 收起态无底部收起按钮，后卡不可见
        rule.onNodeWithText("翠羽音乐").assertIsDisplayed()
        rule.onNodeWithText("雾岛电台").assertDoesNotExist()
        rule.onNodeWithContentDescription("收起账号管理").assertDoesNotExist()

        // 触控取消不应误展开
        rule.onNodeWithText("翠羽音乐").performTouchInput {
            down(center)
            moveBy(Offset(0f, 80f))
            cancel()
        }
        rule.waitForIdle()
        rule.onNodeWithText("雾岛电台").assertDoesNotExist()

        // 点击露边展开后，底部显示低存在感「收起」轻胶囊
        rule.onNodeWithContentDescription("展开更多已安装音源").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("雾岛电台").assertIsDisplayed()
        rule.onNodeWithContentDescription("收起账号管理").assertIsDisplayed()

        // 排序态自动隐藏底部「收起」胶囊，退出排序后恢复
        rule.onNodeWithText("排序").performClick()
        rule.waitForIdle()
        rule.onNodeWithContentDescription("收起账号管理").assertDoesNotExist()
        rule.onNodeWithText("完成排序").performClick()
        rule.waitForIdle()
        rule.onNodeWithContentDescription("收起账号管理").assertIsDisplayed()

        // 点击底部「收起」收起叠卡并将视口锚定回顶部账号管理位
        rule.onNodeWithContentDescription("收起账号管理").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("雾岛电台").assertDoesNotExist()
        assertEquals(0, listState.firstVisibleItemIndex)
        assertEquals(0, listState.firstVisibleItemScrollOffset)
    }

    @Test
    fun monochromeGlyphDetectionProtectsFilledRoundedSquareIcons() {
        // 1. 含彩色圆角底与白色图形的图标：有透明四角但不应判定为单色剪影（防止刷成纯白方块）
        val roundedColored = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888)
        for (y in 0 until 32) {
            for (x in 0 until 32) {
                val corner = (x < 5 || x >= 27) && (y < 5 || y >= 27)
                if (corner) {
                    roundedColored.setPixel(x, y, 0x00000000)
                } else if (x in 11..20 && y in 11..20) {
                    roundedColored.setPixel(x, y, 0xFFFFFFFF.toInt())
                } else {
                    roundedColored.setPixel(x, y, 0xFFE53935.toInt())
                }
            }
        }
        assertTrue(hasTransparentBitmapCorners(roundedColored))
        assertFalse(isMonochromeAlphaGlyph(roundedColored))

        // 2. 纯透明底单色剪影图标：应判定为单色剪影并允许白染
        val monochromeSilhouette = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888)
        for (y in 0 until 32) {
            for (x in 0 until 32) {
                val insideGlyph = x in 10..21 && y in 8..23
                monochromeSilhouette.setPixel(x, y, if (insideGlyph) 0xFF1A1A1A.toInt() else 0x00000000)
            }
        }
        assertTrue(hasTransparentBitmapCorners(monochromeSilhouette))
        assertTrue(isMonochromeAlphaGlyph(monochromeSilhouette))

        // 3. 四角不透明实底图标：不白染且需要圆形裁切
        val opaqueSquare = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888)
        opaqueSquare.eraseColor(0xFF1DB954.toInt())
        assertFalse(hasTransparentBitmapCorners(opaqueSquare))
        assertFalse(isMonochromeAlphaGlyph(opaqueSquare))
    }

    @Test
    fun homeFilterAllToSingleToAllRemainsIndependentOfNonInteractiveAvatar() {
        var selected by mutableStateOf("aggregate")
        val accounts = listOf(primarySource, secondarySource)
        rule.setContent {
            val spec = LiquidGlassSpec.Dark
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                WindowContent(emptyList(), WindowInsets(0)) {
                    MainHeaderBar(
                        activeTab = TAB_HOME,
                        isDarkTheme = true,
                        isLight = false,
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

        // 唱片室首页头像严格非交互且不加菜单
        rule.onNodeWithContentDescription("默认头像").assertIsDisplayed().assertHasNoClickAction()
        rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()

        // 全部 -> 单平台 -> 全部 完整闭环，不修改主音源头像状态
        rule.onNodeWithContentDescription("切换音乐平台：全部平台").performClick()
        rule.onNodeWithText("绯红").performClick()
        assertEquals("crimson", selected)
        rule.onNodeWithContentDescription("默认头像").assertIsDisplayed().assertHasNoClickAction()

        rule.onNodeWithContentDescription("切换音乐平台：绯红").performClick()
        rule.onNodeWithText("翠羽").performClick()
        assertEquals("emerald", selected)

        rule.onNodeWithContentDescription("切换音乐平台：翠羽").performClick()
        rule.onNodeWithText("全部平台").performClick()
        assertEquals("aggregate", selected)
    }
}
