// 新发现和搜索页共用的目录弹层，以及设置页的主题和音质操作。
package dev.codaomni.android.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.material3.Text
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*

internal data class HomeMenu(
    val signedIn: Int = 0,
    val local: Int = 0,
    val available: Int? = null,
    val quality: String = "自动最高",
    val store: Boolean = false,
    val theme: (Boolean) -> Unit = {},
    val themeFrom: ((Boolean, Offset) -> Unit)? = null,
    val themeImmediate: ((Boolean) -> Unit)? = null,
    val sources: () -> Unit = {},
)

internal val LocalHomeMenu = compositionLocalOf { HomeMenu() }

@Composable
internal fun HomeMenuHost(
    spec: LiquidGlassSpec, backdrop: LiquidGlassBackdropHost?, menu: HomeMenu,
    onNavigate: (ProfileSubpage) -> Unit, home: Boolean = false, foreground: Boolean = true,
    motion: Boolean = true,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    content: @Composable (open: () -> Unit, visible: Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var visible by remember { mutableStateOf(false) }
    val scale = scope.coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
    val reduce = !motion || !LocalMotion.current || scale < 1f
    LaunchedEffect(home, foreground) { if (home || !foreground) visible = false }
    CompositionLocalProvider(LocalHomeMenu provides menu, LocalGlassSpec provides spec) {
        Box(Modifier.fillMaxSize().onPreviewKeyEvent {
            if (it.key == Key.Escape && it.type == KeyEventType.KeyDown && visible) {
                visible = false
                true
            } else false
        }) {
            BackHandler(visible) { visible = false }
            content({ if (!home) visible = true }, visible)
            AnimatedVisibility(visible, enter = fadeIn(tween(200)), exit = fadeOut(tween(160))) {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(if (spec.isLight) .30f else .50f))
                    .clickable { visible = false })
            }
            AnimatedVisibility(visible, Modifier.align(Alignment.BottomCenter),
                enter = if (reduce) fadeIn(tween(140)) else slideInVertically(tween(240, easing = indexEase)) { it },
                exit = if (reduce) fadeOut(tween(140)) else slideOutVertically(tween(180, easing = indexEase)) { it }) {
                CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop) {
                    Column(Modifier.windowInsetsPadding(safeInsets.only(WindowInsetsSides.Top))
                        .widthIn(max = 520.dp).fillMaxWidth().menuGlass(spec, IndexRadii.Sheet)
                        .windowInsetsPadding(safeInsets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)
                        .padding(top = 10.dp, bottom = 20.dp)) {
                        Box(Modifier.align(Alignment.CenterHorizontally).size(38.dp, 4.dp)
                            .background(spec.foregroundInk.copy(.22f), CircleShape))
                        DirectorySheet(spec, visible, { visible = false }) { destination ->
                            visible = false
                            onNavigate(destination)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DirectorySheet(spec: LiquidGlassSpec, active: Boolean, close: () -> Unit, navigate: (ProfileSubpage) -> Unit) {
    val menu = LocalHomeMenu.current
    val large = LocalDensity.current.fontScale > 1.2f
    var themeRowOrigin by remember { mutableStateOf(Offset.Unspecified) }
    val description = if (active) Modifier.semantics { paneTitle = "管理目录，共五项" } else Modifier.clearAndSetSemantics {}
    Column(Modifier.fillMaxWidth().then(description).grooves(spec)) {
        val frame = Modifier.heightIn(min = 50.dp)
        Row(frame.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            IndexMark(spec)
            Text(if (large) "目录" else "INDEX", Modifier.weight(1f).padding(start = 10.dp),
                fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace,
                letterSpacing = .55.sp, color = spec.foregroundInk)
            LiquidGlassOrbButton(32.dp, close, isLight = spec.isLight, touchSize = 48.dp) {
                CodaSfIcon(CodaSfGlyph.Close, spec.foregroundInk, 14.dp, contentDescription = "关闭菜单")
            }
        }
        val leadingWidth = IndexSlotIconSpec.SlotSize + 12.dp
        listOf("音乐平台与插件", "外观模式", "音质与缓存", "听歌报告", "设置与关于").forEachIndexed { i, label ->
            val value = when (i) {
                0 -> "${menu.signedIn} 已登录"
                1 -> if (spec.isLight) "浅色" else "深色"
                2 -> menu.quality.ifBlank { "自动最高" }
                else -> null
            }
            Spacer(Modifier.fillMaxWidth().padding(start = if (i == 0) 0.dp else leadingWidth)
                .height(.5.dp).background(spec.rule))
            Row(frame.fillMaxWidth()
                .then(if (i == 1) Modifier.onGloballyPositioned { coords ->
                    val pos = coords.positionInRoot()
                    themeRowOrigin = Offset(pos.x + coords.size.width * 0.72f, pos.y + coords.size.height / 2f)
                } else Modifier)
                .iosTactileClickable(enabled = active, role = Role.Button) {
                    when (i) {
                        0 -> navigate(ProfileSubpage.PLATFORM_MANAGER)
                        1 -> menu.themeFrom?.invoke(spec.isLight, themeRowOrigin) ?: menu.theme(spec.isLight)
                        3 -> navigate(ProfileSubpage.REPORT)
                        else -> navigate(ProfileSubpage.SETTINGS)
                    }
                },
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(leadingWidth).clearAndSetSemantics {}, contentAlignment = Alignment.CenterStart) {
                    IndexSlotIcon(i, spec)
                }
                Column(Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(
                        label,
                        fontSize = 15.sp,
                        color = spec.foregroundInk,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (large && value != null) Text(
                        value,
                        fontSize = 12.sp,
                        color = spec.indexMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                if (value == null) CodaSfIcon(CodaSfGlyph.ChevronRight, spec.indexMuted, 11.dp)
                else if (!large) Text(value, color = spec.indexMuted, fontSize = 12.sp, maxLines = 1, softWrap = false)
            }
        }
    }
}
