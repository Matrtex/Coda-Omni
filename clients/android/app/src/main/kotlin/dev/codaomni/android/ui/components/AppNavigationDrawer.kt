// 左上角抽屉承载管理功能，设置页在抽屉内打开，关闭后保留当前标签与滚动位置。
package dev.codaomni.android.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.screens.SettingsScreen
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.launch

internal object PanelTypography {
    val title = TextStyle(fontSize = 18.sp, lineHeight = 25.sp, fontWeight = FontWeight.SemiBold)
    val section = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.SemiBold)
    val item = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium)
    val value = TextStyle(fontSize = 13.sp, lineHeight = 19.sp, fontWeight = FontWeight.Normal)
}

@Composable
internal fun AppNavigationDrawer(
    spec: LiquidGlassSpec,
    bridge: BridgeApiClient,
    backdrop: LiquidGlassBackdropHost?,
    onRefresh: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    content: @Composable (open: () -> Unit, visible: Boolean) -> Unit,
) {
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
        scrimColor = Color.Black.copy(alpha = 0.29f),
        drawerContent = {
            // 菜单贴近左上入口并按内容测量。设置列表更长，仍在侧栏内独立滚动。
            val frame = if (settings) Modifier.fillMaxHeight() else Modifier
                .windowInsetsPadding(safeInsets)
                .padding(horizontal = 12.dp, vertical = 8.dp)
            BoxWithConstraints(frame) {
                val width = if (settings) minOf(324.dp, maxWidth * 0.86f) else minOf(264.dp, maxWidth)
                val inner = if (settings) {
                    Modifier.windowInsetsPadding(safeInsets)
                } else {
                    Modifier.verticalScroll(rememberScrollState())
                }
                CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop.takeIf { visible }) {
                    Column(
                        Modifier.width(width)
                            .then(if (settings) Modifier.fillMaxHeight() else Modifier)
                            .iosLiquidGlass(
                                cornerRadius = if (settings) 0.dp else 24.dp, tintAlpha = 0.86f,
                                elevation = if (settings) 0.dp else 8.dp, isLight = spec.isLight,
                                blurRadius = if (spec.isLight) 18.dp else 20.dp,
                            )
                            .background(spec.pageCanvas.copy(alpha = if (spec.isLight) 0.58f else 0.48f))
                            .then(inner),
                    ) {
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(end = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (settings) {
                                IconButton(onClick = { settings = false }, modifier = Modifier.size(48.dp)) {
                                    CodaSfIcon(
                                        CodaSfGlyph.ChevronLeft,
                                        tint = spec.foregroundInk,
                                        size = 18.dp,
                                        contentDescription = "返回抽屉菜单",
                                    )
                                }
                            }
                            Text(
                                if (settings) "设置与关于" else "Coda-Omni",
                                Modifier.weight(1f).padding(start = if (settings) 0.dp else 18.dp),
                                color = if (settings) spec.foregroundInk else spec.mutedInk,
                                style = if (settings) PanelTypography.title else PanelTypography.section,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            IconButton(onClick = ::close, modifier = Modifier.size(48.dp)) {
                                Box(
                                    modifier = Modifier.size(26.dp).background(spec.trackBg, CircleShape),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    CodaSfIcon(
                                        CodaSfGlyph.Close,
                                        tint = spec.secondaryInk,
                                        size = 13.dp,
                                        contentDescription = "关闭菜单",
                                    )
                                }
                            }
                        }
                        HorizontalDivider(Modifier.padding(horizontal = 18.dp), color = spec.dividerColor)
                        if (settings) {
                            Column(Modifier.padding(horizontal = 16.dp)) {
                                SettingsScreen(bridge, spec.isLight, onRefresh)
                            }
                        } else {
                            Column(Modifier.padding(vertical = 6.dp)) {
                                DrawerAction("音乐平台与账号", CodaIconKind.AllPlatforms, spec) {
                                    close()
                                    onNavigate(ProfileSubpage.PLATFORM_MANAGER)
                                }
                                DrawerAction("本地音乐", CodaIconKind.LocalMusic, spec) {
                                    close()
                                    onNavigate(ProfileSubpage.LOCAL)
                                }
                                DrawerAction("设置与关于", CodaIconKind.Settings, spec) { settings = true }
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
private fun DrawerAction(label: String, icon: CodaIconKind, spec: LiquidGlassSpec, action: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(onClick = action)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 齿轮的图形占满画布，另外两个图标自带内边距。统一视觉尺寸及标签起点。
        Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
            CodaIcon(icon, tint = spec.secondaryInk, size = if (icon == CodaIconKind.Settings) 18.dp else 22.dp)
        }
        Text(label, color = spec.foregroundInk, style = PanelTypography.item)
    }
}
