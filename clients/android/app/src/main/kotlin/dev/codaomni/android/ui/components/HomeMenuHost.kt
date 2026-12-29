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
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.key.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.*
import androidx.compose.ui.unit.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlin.math.abs

internal data class HomeMenu(
    val signedIn: Int = 0, val local: Int = 0,
    val available: Int? = null, val store: Boolean = false, val theme: (Boolean) -> Unit = {},
    val sources: () -> Unit = {},
)

internal val LocalHomeMenu = compositionLocalOf { HomeMenu() }
internal val LocalTurn = compositionLocalOf<SleeveTurn?> { null }

internal class SleeveTurn(private val scope: CoroutineScope) {
    val phase = Animatable(0f, visibilityThreshold = .0025f)
    val trigger = FocusRequester()
    var wantsB by mutableStateOf(false)
        private set
    var sheet by mutableStateOf(false)
    var reduced by mutableStateOf(false)
    var candidate: String? by mutableStateOf(null)
    var bound by mutableStateOf<String?>(null)
    var scrolling by mutableStateOf(false)
    var navigate: (Int) -> Unit = {}
    private var pending: Job? = null
    val ready by derivedStateOf {
        abs(phase.value - (if (wantsB) 1f else 0f)) <= .01f && abs(phase.velocity) <= .5f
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
            else phase.animateTo(goal, spring(.84f, 170f, .0025f), velocity)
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
        turn.navigate = { i ->
            if (!navigating && (turn.sheet || (turn.wantsB && turn.ready))) {
                navigating = true
                shop = i == 1
                turn.sheet = false
                onNavigate(when (i) {
                    0, 1 -> ProfileSubpage.PLATFORM_MANAGER
                    2 -> ProfileSubpage.LOCAL
                    3 -> ProfileSubpage.RECENT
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
                        .widthIn(max = 520.dp).fillMaxWidth().menuGlass(spec, 30.dp)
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
internal fun RecordIndex(spec: LiquidGlassSpec, turn: SleeveTurn, sheet: Boolean) {
    val menu = LocalHomeMenu.current
    val active = if (sheet) turn.sheet else turn.ready && turn.wantsB && turn.bound != null
    val first = remember { FocusRequester() }
    val large = LocalDensity.current.fontScale > 1.2f
    LaunchedEffect(active) { if (active && !sheet) first.requestFocus() }
    val description = if (active) Modifier.semantics { paneTitle = "管理目录，共五项" } else Modifier.clearAndSetSemantics {}
    Column(Modifier.fillMaxWidth().then(description).grooves(spec)) {
        val frame = if (sheet) Modifier.heightIn(min = 50.dp) else Modifier.weight(1f)
        Row(frame.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            IndexMark(spec)
            Text(if (large) "目录" else "CODA / INDEX", Modifier.weight(1f).padding(start = 10.dp),
                fontSize = 12.sp, fontWeight = FontWeight.Bold, fontFamily = FontFamily.Monospace,
                letterSpacing = .55.sp, color = spec.foregroundInk)
            if (sheet) LiquidGlassOrbButton(32.dp, { turn.close() }, isLight = spec.isLight, touchSize = 48.dp) {
                CodaSfIcon(CodaSfGlyph.Close, spec.foregroundInk, 14.dp, contentDescription = "关闭菜单")
            } else Text("B 面", fontSize = 12.sp, color = spec.indexMuted)
        }
        listOf("音乐平台与账号", "插件商店", "本地音乐", "最近播放", "设置与关于").forEachIndexed { i, label ->
            val value = when (i) {
                0 -> "${menu.signedIn} 个已登录"
                1 -> menu.available?.let { "$it 个可获取" }
                2 -> "${menu.local} 首"
                else -> null
            }
            Spacer(Modifier.fillMaxWidth().padding(start = if (i == 0) 0.dp else 32.dp)
                .height(.5.dp).background(spec.rule))
            Row(frame.fillMaxWidth().graphicsLayer {
                val e = if (sheet || turn.reduced) 1f else rowReveal(turn.phase.value, i)
                alpha = e
                translationY = 4.dp.toPx() * (1 - e)
            }.then(if (i == 0) Modifier.focusRequester(first) else Modifier)
                .then(if (active) Modifier.iosTactileClickable(role = Role.Button) { turn.navigate(i) } else Modifier),
                verticalAlignment = Alignment.CenterVertically) {
                Text("0${i + 1}", Modifier.width(32.dp).clearAndSetSemantics {}, fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp, color = spec.indexMuted)
                Column(Modifier.weight(1f)) {
                    Text(label, fontSize = 15.sp, color = spec.foregroundInk, fontWeight = FontWeight.Medium)
                    if (large && value != null) Text(value, fontSize = 12.sp, color = spec.indexMuted)
                }
                if (value == null) CodaSfIcon(CodaSfGlyph.ChevronRight, spec.indexMuted, 11.dp)
                else if (!large) Text(value, color = spec.indexMuted, fontSize = 12.sp)
            }
        }
    }
}
