// 目录和唱片封套共用单相位。翻面期间不拦截顶栏，返回先交给更高层的弹窗。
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
import androidx.compose.ui.focus.*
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
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlin.math.abs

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
internal val LocalTurn = compositionLocalOf<SleeveTurn?> { null }

internal const val SleeveFlipVisibilityThreshold = 0.0002f
internal val SleeveFlipSpring: SpringSpec<Float> = spring(
    dampingRatio = Spring.DampingRatioNoBouncy,
    stiffness = 200f,
    visibilityThreshold = SleeveFlipVisibilityThreshold,
)

internal class SleeveTurn(private val scope: CoroutineScope) {
    val phase = Animatable(0f, visibilityThreshold = SleeveFlipVisibilityThreshold)
    val trigger = FocusRequester()
    var wantsB by mutableStateOf(false)
        private set
    var sheet by mutableStateOf(false)
    var reduced by mutableStateOf(false)
    var candidate: String? by mutableStateOf(null)
    var bound by mutableStateOf<String?>(null)
    var scrolling by mutableStateOf(false)
    var navigate: (Int) -> Unit = {}
    var toggleTheme: (Offset) -> Unit = {}
    private var pending: Job? = null
    val ready by derivedStateOf {
        abs(phase.value - (if (wantsB) 1f else 0f)) <= .01f && (!phase.isRunning || abs(phase.velocity) <= .5f)
    }
    val locked by derivedStateOf { wantsB || !ready || sheet }

    fun toggle(canTurn: () -> Boolean) {
        if (sheet) { sheet = false; return }
        if (wantsB) { close(); return }
        wantsB = true
        pending = scope.launch(start = CoroutineStart.UNDISPATCHED) {
            if (scrolling) snapshotFlow { scrolling }.first { !it }
            if (!canTurn() || candidate == null) {
                wantsB = false
                sheet = true
            } else {
                bound = candidate
                animate(true)
            }
        }
    }

    fun close() {
        pending?.cancel()
        sheet = false
        if (!wantsB) return
        wantsB = false
        animate(false)
    }

    private fun animate(back: Boolean) {
        val velocity = phase.velocity
        scope.launch(start = CoroutineStart.UNDISPATCHED) {
            val goal = if (back) 1f else 0f
            if (coroutineContext[MotionDurationScale]?.scaleFactor == 0f) phase.snapTo(goal)
            else if (reduced) phase.animateTo(goal, tween(140, easing = LinearEasing))
            else phase.animateTo(goal, SleeveFlipSpring, velocity)
            if (!back) bound = null
        }
    }

    suspend fun reset() {
        pending?.cancel()
        wantsB = false
        sheet = false
        bound = null
        phase.snapTo(0f)
    }
}

@Composable
internal fun HomeMenuHost(
    spec: LiquidGlassSpec, backdrop: LiquidGlassBackdropHost?, menu: HomeMenu,
    onNavigate: (ProfileSubpage) -> Unit, home: Boolean = true, foreground: Boolean = true,
    motion: Boolean = true, atTop: () -> Boolean = { true },
    safeInsets: WindowInsets = WindowInsets.safeDrawing,
    content: @Composable (open: () -> Unit, visible: Boolean) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val turn = remember { SleeveTurn(scope) }
    var shop by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(false) }
    var navigating by remember { mutableStateOf(false) }
    val scale = scope.coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
    val reduce = !motion || !LocalMotion.current || scale < 1f
    SideEffect {
        turn.reduced = reduce
        turn.toggleTheme = { origin ->
            val ready = turn.sheet || (turn.wantsB && turn.ready)
            if (ready) {
                val nextDark = spec.isLight
                menu.themeFrom?.invoke(nextDark, origin) ?: menu.theme(nextDark)
            }
        }
        turn.navigate = { i ->
            val ready = turn.sheet || (turn.wantsB && turn.ready)
            if (ready && i == 1) {
                turn.toggleTheme(Offset.Unspecified)
            } else if (!navigating && ready) {
                navigating = true
                shop = false
                turn.sheet = false
                onNavigate(when (i) {
                    0 -> ProfileSubpage.PLATFORM_MANAGER
                    2 -> ProfileSubpage.SETTINGS
                    3 -> ProfileSubpage.REPORT
                    else -> ProfileSubpage.SETTINGS
                })
            }
        }
    }
    LaunchedEffect(home, foreground, turn.candidate, turn.bound) {
        if (!home || !foreground || (turn.bound != null && turn.candidate != turn.bound)) turn.reset()
    }
    LaunchedEffect(home) { if (home) shop = false }
    val restore = turn.bound != null && !turn.wantsB
    LaunchedEffect(restore) { if (restore && home) turn.trigger.requestFocus() }
    CompositionLocalProvider(LocalHomeMenu provides menu.copy(store = shop), LocalGlassSpec provides spec,
        LocalTurn provides turn) {
        Box(Modifier.fillMaxSize().onPreviewKeyEvent {
            if (it.key == Key.Escape && it.type == KeyEventType.KeyDown && turn.locked) {
                turn.close()
                true
            } else false
        }) {
            BackHandler(turn.locked) { turn.close() }
            content({
                navigating = false
                if (!turn.wantsB) shop = false
                turn.toggle { home && atTop() }
            }, turn.sheet)
            AnimatedVisibility(turn.sheet, enter = fadeIn(tween(200)), exit = fadeOut(tween(160))) {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(if (spec.isLight) .30f else .50f))
                    .clickable { turn.close() })
            }
            AnimatedVisibility(turn.sheet, Modifier.align(Alignment.BottomCenter),
                enter = if (reduce) fadeIn(tween(140)) else slideInVertically(tween(240, easing = indexEase)) { it },
                exit = if (reduce) fadeOut(tween(140)) else slideOutVertically(tween(180, easing = indexEase)) { it }) {
                CompositionLocalProvider(LocalLiquidGlassBackdrop provides backdrop) {
                    Column(Modifier.windowInsetsPadding(safeInsets.only(WindowInsetsSides.Top))
                        .widthIn(max = 520.dp).fillMaxWidth().menuGlass(spec, IndexRadii.Sheet)
                        .windowInsetsPadding(safeInsets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)
                        .padding(top = 10.dp, bottom = 20.dp)) {
                        Box(Modifier.align(Alignment.CenterHorizontally).size(38.dp, 4.dp)
                            .background(spec.foregroundInk.copy(.22f), CircleShape))
                        RecordIndex(spec, turn, true)
                    }
                }
            }
        }
    }
}

internal fun rowReveal(p: Float, i: Int): Float {
    val r = ((p - .74f - .025f * i) / .15f).coerceIn(0f, 1f)
    return r * r * (3 - 2 * r)
}

@Composable
internal fun RecordIndex(spec: LiquidGlassSpec, turn: SleeveTurn, sheet: Boolean, compact: Boolean = false) {
    val menu = LocalHomeMenu.current
    val active = if (sheet) turn.sheet else turn.ready && turn.wantsB && turn.bound != null
    val first = remember { FocusRequester() }
    val large = LocalDensity.current.fontScale > 1.2f
    var themeRowOrigin by remember { mutableStateOf(Offset.Unspecified) }
    LaunchedEffect(active) { if (active && !sheet) first.requestFocus() }
    val description = if (active) Modifier.semantics { paneTitle = "管理目录，共五项" } else Modifier.clearAndSetSemantics {}
    val containerModifier = if (sheet) {
        Modifier.fillMaxWidth().then(description).grooves(spec)
    } else {
        Modifier.fillMaxSize().then(description).grooves(spec)
            .padding(vertical = if (compact) 10.dp else 14.dp)
    }
    Column(containerModifier) {
        val frame = if (sheet) Modifier.heightIn(min = 50.dp) else Modifier.weight(1f)
        if (sheet) {
            Row(frame.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IndexMark(spec)
                Text(if (large) "目录" else "INDEX", Modifier.weight(1f).padding(start = 10.dp),
                    fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace,
                    letterSpacing = .55.sp, color = spec.foregroundInk)
                LiquidGlassOrbButton(32.dp, { turn.close() }, isLight = spec.isLight, touchSize = 48.dp) {
                    CodaSfIcon(CodaSfGlyph.Close, spec.foregroundInk, 14.dp, contentDescription = "关闭菜单")
                }
            }
        }
        val useCompactIcons = !sheet && compact
        val iconSlotSize = if (useCompactIcons) IndexSlotIconSpec.CompactSlotSize else IndexSlotIconSpec.SlotSize
        val iconGap = if (useCompactIcons) 10.dp else 12.dp
        val leadingWidth = iconSlotSize + iconGap
        listOf("音乐平台与插件", "外观模式", "音质与缓存", "听歌报告", "设置与关于").forEachIndexed { i, label ->
            val value = when (i) {
                0 -> "${menu.signedIn} 已登录"
                1 -> if (spec.isLight) "浅色" else "深色"
                2 -> menu.quality.ifBlank { "自动最高" }
                else -> null
            }
            if (sheet || i > 0) {
                Spacer(Modifier.fillMaxWidth().padding(start = if (i == 0) 0.dp else leadingWidth)
                    .height(.5.dp).background(spec.rule))
            }
            Row(frame.fillMaxWidth()
                .then(if (i == 1) Modifier.onGloballyPositioned { coords ->
                    val pos = coords.positionInRoot()
                    themeRowOrigin = Offset(pos.x + coords.size.width * 0.72f, pos.y + coords.size.height / 2f)
                } else Modifier)
                .graphicsLayer {
                    val e = if (sheet || turn.reduced) 1f else rowReveal(turn.phase.value, i)
                    alpha = e
                    translationY = 4.dp.toPx() * (1 - e)
                }.then(if (i == 0) Modifier.focusRequester(first) else Modifier)
                .iosTactileClickable(enabled = active, role = Role.Button) {
                    if (i == 1) turn.toggleTheme(themeRowOrigin) else turn.navigate(i)
                },
                verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.width(leadingWidth).clearAndSetSemantics {}, contentAlignment = Alignment.CenterStart) {
                    IndexSlotIcon(i, spec, sheet = sheet, compact = useCompactIcons)
                }
                Column(Modifier.weight(1f).padding(end = 8.dp)) {
                    Text(
                        label,
                        fontSize = if (!sheet && compact) 14.sp else 15.sp,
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
