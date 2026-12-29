// 左上角悬浮液态玻璃抽屉弹窗：复用与播放胶囊同一套统一液态玻璃光学体系，内置分组导航与流畅设置页过渡。

package dev.codaomni.android.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.screens.SettingsScreen
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.launch

internal object PanelTypography {
    val title = TextStyle(fontSize = 17.sp, lineHeight = 23.sp, letterSpacing = (-0.25).sp, fontWeight = FontWeight.SemiBold)
    val section = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, letterSpacing = 0.2.sp, fontWeight = FontWeight.SemiBold)
    val item = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, letterSpacing = (-0.15).sp, fontWeight = FontWeight.Medium)
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.Normal)
    val value = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
}

@Composable
internal fun AppNavigationDrawer(
    spec: LiquidGlassSpec,
    bridge: BridgeApiClient,
    backdrop: LiquidGlassBackdropHost?,
    onRefresh: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    enabledPlatformCount: Int = 0,
    localTrackCount: Int = 0,
    content: @Composable (open: () -> Unit, visible: Boolean) -> Unit,
) {
    val pane = dev.codaomni.android.LocalPane.current
    val state = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    var settings by rememberSaveable { mutableStateOf(false) }
    val visible = state.isOpen || state.targetValue == DrawerValue.Open
    LaunchedEffect(visible) { if (!visible) settings = false }
    fun close() {
        scope.launch { state.close() }
    }
    fun back() {
        if (settings) settings = false else close()
    }

    ModalNavigationDrawer(
        drawerState = state,
        // 关闭时不拦截唱片墙、横向歌架与迷你播放器手势。
        gesturesEnabled = state.isOpen,
        scrimColor = Color.Black.copy(alpha = if (spec.isLight) 0.22f else 0.34f),
        drawerContent = {
            BoxWithConstraints(
                modifier = Modifier
                    .windowInsetsPadding(safeInsets)
                    .padding(start = pane.railSpace + 12.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
            ) {
                val targetWidth = if (settings) minOf(336.dp, maxWidth) else minOf(288.dp, maxWidth)
                val animatedWidth by animateDpAsState(
                    targetValue = targetWidth,
                    animationSpec = spring(dampingRatio = 0.86f, stiffness = 360f),
                    label = "drawerGlassWidth",
                )
                CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop.takeIf { visible }) {
                    // 严格复用与播放胶囊/底栏同一套统一液态玻璃光学参数（禁止叠涂不透明底色破坏折射）。
                    // 两个页面各自持有独立滚动容器，避免 AnimatedContent 过渡期间出现嵌套 verticalScroll 无限约束异常。
                    Box(
                        modifier = Modifier
                            .width(animatedWidth)
                            .iosLiquidGlass(
                                cornerRadius = 28.dp,
                                tintAlpha = if (spec.isLight) 0.72f else 0.60f,
                                elevation = if (spec.isLight) 14.dp else 18.dp,
                                isLight = spec.isLight,
                            ),
                    ) {
                        AnimatedContent(
                            targetState = settings,
                            transitionSpec = {
                                if (targetState) {
                                    (slideInHorizontally(spring(dampingRatio = 0.88f, stiffness = 380f)) { it / 5 } + fadeIn(tween(180)))
                                        .togetherWith(slideOutHorizontally(tween(150)) { -it / 6 } + fadeOut(tween(140)))
                                } else {
                                    (slideInHorizontally(spring(dampingRatio = 0.88f, stiffness = 380f)) { -it / 5 } + fadeIn(tween(180)))
                                        .togetherWith(slideOutHorizontally(tween(150)) { it / 6 } + fadeOut(tween(140)))
                                }
                            },
                            label = "drawerPageTransition",
                        ) { inSettings ->
                            if (inSettings) {
                                Column(Modifier.fillMaxWidth().fillMaxHeight()) {
                                    DrawerHeaderRow(
                                        settings = true,
                                        spec = spec,
                                        onBack = { settings = false },
                                        onClose = ::close,
                                    )
                                    HorizontalDivider(
                                        modifier = Modifier.padding(horizontal = 16.dp),
                                        thickness = 0.5.dp,
                                        color = spec.dividerColor,
                                    )
                                    Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 14.dp)) {
                                        SettingsScreen(bridge, spec.isLight, onRefresh)
                                    }
                                }
                            } else {
                                Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                                    DrawerHeaderRow(
                                        settings = false,
                                        spec = spec,
                                        onBack = { settings = false },
                                        onClose = ::close,
                                    )
                                    HorizontalDivider(
                                        modifier = Modifier.padding(horizontal = 16.dp),
                                        thickness = 0.5.dp,
                                        color = spec.dividerColor,
                                    )
                                    DrawerMenuBody(
                                        spec = spec,
                                        enabledPlatformCount = enabledPlatformCount,
                                        localTrackCount = localTrackCount,
                                        onOpenPlatforms = {
                                            close()
                                            onNavigate(ProfileSubpage.PLATFORM_MANAGER)
                                        },
                                        onOpenLocal = {
                                            close()
                                            onNavigate(ProfileSubpage.LOCAL)
                                        },
                                        onOpenSettings = { settings = true },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        },
    ) {
        content({
            focus.clearFocus(force = true)
            settings = false
            scope.launch { state.open() }
        }, visible)
        BackHandler(enabled = visible, onBack = ::back)
    }
}

@Composable
private fun DrawerHeaderRow(
    settings: Boolean,
    spec: LiquidGlassSpec,
    onBack: () -> Unit,
    onClose: () -> Unit,
) {
    val emblemFill = if (spec.isLight) Color(0x0D141518) else Color(0x16FFFFFF)
    val emblemBorder = if (spec.isLight) Color(0x12141518) else Color(0x1CFFFFFF)
    val controlFill = if (spec.isLight) Color(0x0D141518) else Color(0x18FFFFFF)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .padding(start = if (settings) 4.dp else 16.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (settings) {
            IconButton(onClick = onBack, modifier = Modifier.size(48.dp)) {
                Box(
                    modifier = Modifier.size(28.dp).clip(CircleShape).background(controlFill),
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronLeft,
                        tint = spec.foregroundInk,
                        size = 13.dp,
                        contentDescription = "返回抽屉菜单",
                    )
                }
            }
            Text(
                text = "设置与关于",
                color = spec.foregroundInk,
                style = PanelTypography.title,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).padding(start = 2.dp),
            )
        } else {
            val emblemShape = IosSquircleShape(10.dp)
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(emblemShape)
                    .background(emblemFill)
                    .border(0.5.dp, emblemBorder, emblemShape),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.foregroundInk, size = 17.dp)
            }
            Spacer(modifier = Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "Coda-Omni",
                    color = spec.foregroundInk,
                    style = PanelTypography.title,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = "纯净无损播放器",
                    color = spec.mutedInk.copy(alpha = if (spec.isLight) 0.85f else 0.74f),
                    style = PanelTypography.caption,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        IconButton(onClick = onClose, modifier = Modifier.size(48.dp)) {
            Box(
                modifier = Modifier.size(28.dp).clip(CircleShape).background(controlFill),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Close,
                    tint = spec.secondaryInk,
                    size = 12.dp,
                    contentDescription = "关闭菜单",
                )
            }
        }
    }
}

@Composable
private fun DrawerMenuBody(
    spec: LiquidGlassSpec,
    enabledPlatformCount: Int,
    localTrackCount: Int,
    onOpenPlatforms: () -> Unit,
    onOpenLocal: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    val gap = if (dev.codaomni.android.LocalPane.current.landscape) 4.dp else 14.dp
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = gap),
        verticalArrangement = Arrangement.spacedBy(gap),
    ) {
        DrawerSectionGroup(title = "音乐与曲库", spec = spec) {
            DrawerActionRow(
                label = "音乐平台与账号",
                subtitle = if (enabledPlatformCount > 0) "已启用 $enabledPlatformCount 个音乐平台" else "下载与管理外部插件",
                icon = CodaIconKind.AllPlatforms,
                spec = spec,
                onClick = onOpenPlatforms,
            )
            HorizontalDivider(
                modifier = Modifier.padding(start = 56.dp, end = 12.dp),
                thickness = 0.5.dp,
                color = spec.dividerColor,
            )
            DrawerActionRow(
                label = "本地音乐",
                subtitle = if (localTrackCount > 0) "已导入 $localTrackCount 首曲目" else "导入与播放本机音频",
                icon = CodaIconKind.LocalMusic,
                spec = spec,
                onClick = onOpenLocal,
            )
        }

        DrawerSectionGroup(title = "偏好与系统", spec = spec) {
            DrawerActionRow(
                label = "设置与关于",
                subtitle = "缓存、播放权限与版本",
                icon = CodaIconKind.Settings,
                spec = spec,
                onClick = onOpenSettings,
            )
        }
    }
}

@Composable
private fun DrawerSectionGroup(
    title: String,
    spec: LiquidGlassSpec,
    content: @Composable ColumnScope.() -> Unit,
) {
    val groupShape = IosSquircleShape(18.dp)
    val groupFill = if (spec.isLight) Color(0x0A141518) else Color(0x0FFFFFFF)
    val groupBorder = if (spec.isLight) Color(0x0E141518) else Color(0x14FFFFFF)
    Column(verticalArrangement = Arrangement.spacedBy(if (dev.codaomni.android.LocalPane.current.landscape) 2.dp else 6.dp)) {
        Text(
            text = title,
            color = spec.mutedInk.copy(alpha = if (spec.isLight) 0.88f else 0.72f),
            style = PanelTypography.section,
            modifier = Modifier.padding(start = 6.dp),
        )
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(groupShape)
                .background(groupFill)
                .border(0.5.dp, groupBorder, groupShape),
            content = content,
        )
    }
}

@Composable
private fun DrawerActionRow(
    label: String,
    subtitle: String,
    icon: CodaIconKind,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    val badgeShape = IosSquircleShape(10.dp)
    val badgeFill = if (spec.isLight) Color(0x0D141518) else Color(0x16FFFFFF)
    val iconSize = if (icon == CodaIconKind.Settings) 15.5.dp else 17.dp
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .iosTactileClickable(pressedScale = 0.98f, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = if (dev.codaomni.android.LocalPane.current.landscape) 4.dp else 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(32.dp)
                .clip(badgeShape)
                .background(badgeFill),
            contentAlignment = Alignment.Center,
        ) {
            CodaIcon(icon, tint = spec.foregroundInk, size = iconSize)
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(
                text = label,
                color = spec.foregroundInk,
                style = PanelTypography.item,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                color = spec.mutedInk.copy(alpha = if (spec.isLight) 0.85f else 0.72f),
                style = PanelTypography.caption,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronRight,
            tint = spec.mutedInk.copy(alpha = 0.65f),
            size = 12.dp,
        )
    }
}
