// 左上角抽屉承载管理功能，设置页在抽屉内打开，关闭后保留当前标签与滚动位置。
package dev.codaomni.android.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.screens.SettingsScreen
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.launch

@Composable
internal fun AppNavigationDrawer(
    spec: LiquidGlassSpec,
    bridge: BridgeApiClient,
    backdrop: LiquidGlassBackdropHost?,
    onRefresh: () -> Unit,
    onNavigate: (ProfileSubpage) -> Unit,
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
        scrimColor = Color.Black.copy(alpha = 0.18f),
        drawerContent = {
            // 菜单只占左上角三行高度，进入设置后为长内容留出独立滚动区。
            BoxWithConstraints(
                Modifier.safeDrawingPadding().padding(start = 12.dp, top = 8.dp, bottom = 8.dp),
            ) {
                val width = if (settings) minOf(304.dp, maxWidth * 0.80f) else minOf(224.dp, maxWidth * 0.60f)
                val height = if (settings) maxHeight * 0.76f else maxHeight
                CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop.takeIf { visible }) {
                    Column(
                        Modifier.width(width).heightIn(max = height)
                            .iosLiquidGlass(cornerRadius = 22.dp, tintAlpha = 0.32f, elevation = 8.dp, isLight = spec.isLight),
                    ) {
                        Row(
                            Modifier.fillMaxWidth().padding(start = if (settings) 0.dp else 10.dp, end = 2.dp, top = 2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (settings) IconButton(onClick = { settings = false }) {
                                Icon(Icons.AutoMirrored.Filled.ArrowBack, "返回抽屉菜单", tint = spec.foregroundInk)
                            }
                            Text(
                                if (settings) "设置与关于" else "Coda-Omni",
                                Modifier.weight(1f).padding(start = if (settings) 0.dp else 8.dp),
                                color = spec.foregroundInk,
                                fontSize = 16.sp,
                                fontWeight = FontWeight.Bold,
                            )
                            IconButton(onClick = ::close) { Icon(Icons.Default.Close, "关闭菜单", tint = spec.secondaryInk) }
                        }
                        HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = spec.dividerColor)
                        if (settings) {
                            Column(Modifier.padding(horizontal = 16.dp)) {
                                SettingsScreen(bridge, spec.isLight, onRefresh)
                            }
                        } else {
                            Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 6.dp, vertical = 4.dp)) {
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
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(onClick = action).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CodaIcon(icon, tint = spec.secondaryInk, size = 18.dp)
        Text(label, color = spec.foregroundInk, fontSize = 15.sp, fontWeight = FontWeight.Medium)
    }
}
