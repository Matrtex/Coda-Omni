// 首页菜单宿主负责切换方案、边缘手势与同窗口玻璃浮层，页面和播放栏始终保留。
package dev.codaomni.android.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import kotlin.math.abs

internal enum class HomeMenuPlan(val label: String) {
    A("A 底部半屏"), B("B 全高侧栏"), C("C 无抽屉极简");

    companion object {
        const val KEY = "home_menu_comparison"
        fun from(value: String?) = entries.firstOrNull { it.name == value } ?: A
    }
}

internal data class HomeMenu(
    val plan: HomeMenuPlan = HomeMenuPlan.A,
    val avatar: ImageBitmap? = null,
    val name: String = "",
    val enabled: Int = 0,
    val signedIn: Int = 0,
    val local: Int = 0,
    val liked: Int = 0,
    val playlists: Int = 0,
    val select: (HomeMenuPlan) -> Unit = {},
)

internal val LocalHomeMenu = compositionLocalOf { HomeMenu() }

@Composable
internal fun HomeMenuHost(
    spec: LiquidGlassSpec,
    backdrop: LiquidGlassBackdropHost?,
    menu: HomeMenu,
    onNavigate: (ProfileSubpage) -> Unit,
    onPlaylists: () -> Unit = {},
    onProfile: () -> Unit = {},
    layout: HomeLayoutChoice = HomeLayoutChoice(),
    edgeEnabled: Boolean = false,
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    content: @Composable (open: () -> Unit, visible: Boolean) -> Unit,
) {
    val focus = LocalFocusManager.current
    var open by rememberSaveable { mutableStateOf(false) }
    val side = menu.plan == HomeMenuPlan.B
    val visible = open && menu.plan != HomeMenuPlan.C
    val edge = side && edgeEnabled && !visible
    val show = {
        focus.clearFocus(force = true)
        open = true
    }
    val close = { open = false }
    val controls = menu.copy(select = { plan ->
        if (menu.plan != plan) {
            open = plan != HomeMenuPlan.C
            menu.select(plan)
        }
    })
    CompositionLocalProvider(
        LocalHomeMenu provides controls,
        LocalGlassSpec provides spec,
        LocalHomeLayout provides layout.copy(select = { open = false; layout.select(it) }),
    ) {
        BoxWithConstraints(Modifier.fillMaxSize().then(if (edge) Modifier.homeEdgeSwipe(show) else Modifier)) {
            content(show, visible)
            // 只在首页左缘中段让出系统返回手势，保留上下两端和整个右缘。
            if (edge) Box(Modifier.align(Alignment.CenterStart).size(22.dp, 190.dp).systemGestureExclusion())
            AnimatedVisibility(visible, enter = fadeIn(tween(200)), exit = fadeOut(tween(160))) {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = if (spec.isLight) 0.26f else 0.42f))
                    .clickable(remember { MutableInteractionSource() }, indication = null, onClick = close))
            }
            val width = minOf(maxWidth, maxOf(276.dp, minOf(maxWidth * 0.77f, 380.dp)))
            val height = maxHeight
            key(menu.plan) {
                val transition = remember { androidx.compose.animation.core.MutableTransitionState(false) }
                transition.targetState = visible
                AnimatedVisibility(
                    visibleState = transition,
                    modifier = Modifier.align(if (side) Alignment.CenterStart else Alignment.BottomCenter),
                    enter = if (side) slideInHorizontally(tween(265)) { -it } else slideInVertically(tween(265)) { it },
                    exit = if (side) slideOutHorizontally(tween(195)) { -it } else slideOutVertically(tween(195)) { it },
                ) {
                    var expanded by remember { mutableStateOf(false) }
                    val wide = dev.codaomni.android.ui.screens.useTwoColumns()
                    val sheetHeight by animateDpAsState(
                        when {
                            expanded -> height
                            wide -> minOf(height, maxOf(296.dp, height * 0.58f))
                            else -> minOf(height, (height * 0.55f).coerceIn(500.dp, 540.dp))
                        },
                        label = "accountHeight",
                    )
                    val frame = if (side) Modifier.width(width).fillMaxHeight()
                    else Modifier.fillMaxWidth().height(sheetHeight)
                    CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop) {
                        Box(frame.semantics { paneTitle = if (side) "侧边栏" else "个人账户" }) {
                            // 将贴边的两个圆角延伸到视口外，背景贯穿系统栏，安全区仅约束内容。
                            Box(Modifier.matchParentSize().layout { measurable, bounds ->
                                val bleed = 32.dp.roundToPx()
                                val w = bounds.maxWidth
                                val h = bounds.maxHeight
                                val child = measurable.measure(
                                    if (side) Constraints.fixed(w + bleed, h) else Constraints.fixed(w, h + bleed),
                                )
                                layout(w, h) { child.place(if (side) -bleed else 0, 0) }
                            }.menuGlass(spec, 32.dp))
                            val scroll = rememberScrollState()
                            val insets = if (side || sheetHeight >= height) safeInsets
                                else safeInsets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
                            Column(Modifier.fillMaxSize().windowInsetsPadding(insets)
                                .dismissGesture(side, scroll.value == 0, close) { expanded = true }
                                .verticalScroll(scroll).padding(horizontal = if (side) 16.dp else 20.dp)
                                .padding(top = 10.dp, bottom = 14.dp),
                            ) {
                                if (!side) {
                                    Box(Modifier.align(Alignment.CenterHorizontally).size(40.dp, 5.dp)
                                        .background(spec.foregroundInk.copy(alpha = 0.28f), CircleShape))
                                    Spacer(Modifier.height(14.dp))
                                }
                                AccountMenuContent(
                                    side, spec, close,
                                    onNavigate = { close(); onNavigate(it) },
                                    onPlaylists = { close(); onPlaylists() },
                                    onProfile = { close(); onProfile() },
                                )
                            }
                        }
                    }
                }
            }
            BackHandler(visible, close)
        }
    }
}

// 先判断滑动方向，再消费触摸事件，横向歌单和垂直列表仍可从边缘正常滚动。
private fun Modifier.homeEdgeSwipe(open: () -> Unit) = pointerInput(Unit) {
    awaitEachGesture {
        val down = awaitFirstDown(false, PointerEventPass.Initial)
        if (down.position.x > 24.dp.toPx()) return@awaitEachGesture
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            val change = event.changes.firstOrNull { it.id == down.id } ?: break
            if (!change.pressed) break
            val delta = change.position - down.position
            if (abs(delta.y) > viewConfiguration.touchSlop && abs(delta.y) > delta.x) break
            if (delta.x > viewConfiguration.touchSlop) change.consume()
            if (delta.x > 36.dp.toPx()) {
                open()
                break
            }
        }
    }
}

private fun Modifier.dismissGesture(side: Boolean, atTop: Boolean, close: () -> Unit, expand: () -> Unit) =
    pointerInput(side, atTop) {
        awaitEachGesture {
            val down = awaitFirstDown(false, PointerEventPass.Initial)
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                if (!change.pressed) break
                val delta = change.position - down.position
                val primary = if (side) -delta.x else delta.y
                val cross = if (side) delta.y else delta.x
                if (abs(cross) > viewConfiguration.touchSlop && abs(cross) > abs(primary)) break
                if (!side && primary < -24.dp.toPx() && down.position.y < 92.dp.toPx()) {
                    expand()
                    break
                }
                if (primary > 44.dp.toPx() && (side || atTop)) {
                    change.consume()
                    close()
                    break
                }
            }
        }
    }
