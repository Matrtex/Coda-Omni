// 歌词态右上角三点按钮与黏性水状环形（黏球）三级分裂菜单：第一级 -> 第二级 -> 第三级连贯圆形交互。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IOS27_ACCENT_RED
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.drawMetaballBridge
import dev.codaomni.android.ui.components.iosLiquidGlass
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

internal enum class RadialL1 { PLAYBACK, LYRICS, TRACK, COVER }

internal enum class RadialL2 {
    PREV, PLAY_PAUSE, NEXT, MODE_TIMER,
    TRANSLATE, ALIGN, OFFSET,
    LIKE, COMMENTS, QUEUE, AUDIO,
}

internal enum class RadialL3 {
    LOOP, SLEEP,
    OFFSET_MINUS, OFFSET_RESET, OFFSET_PLUS,
    QUALITY, OUTPUT,
}

private data class RadialOrbSpec(
    val id: String,
    val label: String,
    val glyph: CodaSfGlyph,
    val angleDeg: Float,
    val active: Boolean = false,
    val tintOverride: Color? = null,
    val hasChildren: Boolean = false,
    val onClick: () -> Unit,
)

/** 歌词沉浸态右上角唯一三点按钮与三级环形黏球菜单：支持从角落连续分裂 1->2->3 级圆形交互。 */
@Composable
internal fun LyricsRadialGooeyMenu(
    menuOpen: Boolean,
    onMenuOpenChange: (Boolean) -> Unit,
    palette: NowPlayingAccentPalette,
    isPlaying: Boolean,
    isLiked: Boolean,
    loopModeLabel: String,
    sleepMinutesLeft: Int,
    qualityLabel: String,
    canSwitchQuality: Boolean,
    hasTranslation: Boolean,
    showTranslation: Boolean,
    centerAligned: Boolean,
    lyricOffsetMs: Long,
    onBackToCover: () -> Unit,
    onPrev: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onToggleTranslation: () -> Unit,
    onToggleAlign: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    onToggleLike: () -> Unit,
    onOpenComments: () -> Unit,
    onOpenQueue: () -> Unit,
    onOpenQuality: () -> Unit,
    onOpenOutput: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    var activeL1 by remember { mutableStateOf<RadialL1?>(null) }
    var activeL2 by remember { mutableStateOf<RadialL2?>(null) }

    fun collapseAll() {
        activeL2 = null
        activeL1 = null
        onMenuOpenChange(false)
    }

    val l1Progress by animateFloatAsState(
        targetValue = if (menuOpen) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 260f),
        visibilityThreshold = 0.001f,
        label = "radialL1",
    )
    val l2Progress by animateFloatAsState(
        targetValue = if (menuOpen && activeL1 != null) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 250f),
        visibilityThreshold = 0.001f,
        label = "radialL2",
    )
    val l3Progress by animateFloatAsState(
        targetValue = if (menuOpen && activeL1 != null && activeL2 != null) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 240f),
        visibilityThreshold = 0.001f,
        label = "radialL3",
    )

    val l1Specs = listOf(
        RadialOrbSpec(
            id = "l1_playback",
            label = "播控",
            glyph = if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play,
            angleDeg = 176f,
            active = activeL1 == RadialL1.PLAYBACK,
            hasChildren = true,
            onClick = {
                activeL2 = null
                activeL1 = if (activeL1 == RadialL1.PLAYBACK) null else RadialL1.PLAYBACK
            },
        ),
        RadialOrbSpec(
            id = "l1_lyrics",
            label = "歌词",
            glyph = CodaSfGlyph.Sliders,
            angleDeg = 148f,
            active = activeL1 == RadialL1.LYRICS,
            hasChildren = true,
            onClick = {
                activeL2 = null
                activeL1 = if (activeL1 == RadialL1.LYRICS) null else RadialL1.LYRICS
            },
        ),
        RadialOrbSpec(
            id = "l1_track",
            label = "音乐",
            glyph = CodaSfGlyph.Queue,
            angleDeg = 120f,
            active = activeL1 == RadialL1.TRACK,
            hasChildren = true,
            onClick = {
                activeL2 = null
                activeL1 = if (activeL1 == RadialL1.TRACK) null else RadialL1.TRACK
            },
        ),
        RadialOrbSpec(
            id = "l1_cover",
            label = "封面",
            glyph = CodaSfGlyph.ChevronDown,
            angleDeg = 92f,
            onClick = {
                collapseAll()
                onBackToCover()
            },
        ),
    )

    val l2Specs: List<RadialOrbSpec> = when (activeL1) {
        RadialL1.PLAYBACK -> listOf(
            RadialOrbSpec("l2_prev", "上一首", CodaSfGlyph.Backward, 174f, onClick = onPrev),
            RadialOrbSpec(
                "l2_play", if (isPlaying) "暂停" else "播放",
                if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play, 152f,
                active = true, onClick = onTogglePlay,
            ),
            RadialOrbSpec("l2_next", "下一首", CodaSfGlyph.Forward, 130f, onClick = onNext),
            RadialOrbSpec(
                "l2_mode_timer", "模式", CodaSfGlyph.RepeatAll, 108f,
                active = activeL2 == RadialL2.MODE_TIMER, hasChildren = true,
                onClick = { activeL2 = if (activeL2 == RadialL2.MODE_TIMER) null else RadialL2.MODE_TIMER },
            ),
        )
        RadialL1.LYRICS -> buildList {
            if (hasTranslation) {
                add(
                    RadialOrbSpec(
                        "l2_trans", "译文", CodaSfGlyph.Translate, 168f,
                        active = showTranslation, onClick = onToggleTranslation,
                    ),
                )
            }
            add(
                RadialOrbSpec(
                    "l2_align", if (centerAligned) "居中" else "左齐",
                    if (centerAligned) CodaSfGlyph.AlignCenter else CodaSfGlyph.AlignLeft,
                    if (hasTranslation) 142f else 156f,
                    active = true, onClick = onToggleAlign,
                ),
            )
            add(
                RadialOrbSpec(
                    "l2_offset", "偏移", CodaSfGlyph.Timer,
                    if (hasTranslation) 116f else 124f,
                    active = activeL2 == RadialL2.OFFSET || lyricOffsetMs != 0L, hasChildren = true,
                    onClick = { activeL2 = if (activeL2 == RadialL2.OFFSET) null else RadialL2.OFFSET },
                ),
            )
        }
        RadialL1.TRACK -> listOf(
            RadialOrbSpec(
                "l2_like", if (isLiked) "已喜欢" else "喜欢",
                if (isLiked) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline, 172f,
                active = isLiked, tintOverride = if (isLiked) IOS27_ACCENT_RED else null,
                onClick = onToggleLike,
            ),
            RadialOrbSpec("l2_comments", "评论", CodaSfGlyph.Comments, 150f, onClick = { collapseAll(); onOpenComments() }),
            RadialOrbSpec("l2_queue", "队列", CodaSfGlyph.Queue, 128f, onClick = { collapseAll(); onOpenQueue() }),
            RadialOrbSpec(
                "l2_audio", "音质", CodaSfGlyph.AudioQuality, 106f,
                active = activeL2 == RadialL2.AUDIO, hasChildren = true,
                onClick = { activeL2 = if (activeL2 == RadialL2.AUDIO) null else RadialL2.AUDIO },
            ),
        )
        else -> emptyList()
    }

    val shortLoop = loopModeLabel.take(2).ifBlank { "循环" }
    val l3Specs: List<RadialOrbSpec> = when (activeL2) {
        RadialL2.MODE_TIMER -> listOf(
            RadialOrbSpec("l3_loop", shortLoop, CodaSfGlyph.RepeatAll, 134f, active = true, onClick = onCycleLoopMode),
            RadialOrbSpec(
                "l3_sleep", if (sleepMinutesLeft > 0) "${sleepMinutesLeft}分" else "定时",
                CodaSfGlyph.Timer, 108f, active = sleepMinutesLeft > 0, onClick = onCycleSleepTimer,
            ),
        )
        RadialL2.OFFSET -> listOf(
            RadialOrbSpec("l3_off_m", "-0.5s", CodaSfGlyph.ChevronLeft, 152f, onClick = { onAdjustLyricOffset(-500L) }),
            RadialOrbSpec(
                "l3_off_r", "%.1fs".format(lyricOffsetMs / 1000.0), CodaSfGlyph.Reset, 128f,
                active = lyricOffsetMs != 0L, onClick = { onAdjustLyricOffset(-lyricOffsetMs) },
            ),
            RadialOrbSpec("l3_off_p", "+0.5s", CodaSfGlyph.ChevronRight, 104f, onClick = { onAdjustLyricOffset(500L) }),
        )
        RadialL2.AUDIO -> buildList {
            if (canSwitchQuality) {
                add(
                    RadialOrbSpec(
                        "l3_quality", qualityLabel.take(4).ifBlank { "音质" },
                        CodaSfGlyph.AudioQuality, 134f, active = true,
                        onClick = { collapseAll(); onOpenQuality() },
                    ),
                )
            }
            add(
                RadialOrbSpec(
                    "l3_output", "输出", CodaSfGlyph.Headphones,
                    if (canSwitchQuality) 108f else 122f,
                    onClick = { collapseAll(); onOpenOutput() },
                ),
            )
        }
        else -> emptyList()
    }

    BoxWithConstraints(modifier = modifier.fillMaxSize().safeDrawingPadding()) {
        val anchorSize = 44.dp
        val orbSize = 44.dp
        val marginEnd = 16.dp
        val marginTop = 10.dp
        val anchorCenter = with(density) {
            Offset(
                x = (maxWidth - marginEnd - anchorSize * 0.5f).toPx(),
                y = (marginTop + anchorSize * 0.5f).toPx(),
            )
        }

        // 动态半径适配窄屏/宽屏，确保三级圆球与文字标签清晰分离且完整落在视口内
        val maxSpanPx = with(density) { (minOf(maxWidth, maxHeight) - 52.dp).coerceAtLeast(180.dp).toPx() }
        val r1Px = (maxSpanPx * 0.37f).coerceIn(with(density) { 102.dp.toPx() }, with(density) { 132.dp.toPx() })
        val r2Px = (maxSpanPx * 0.68f).coerceIn(with(density) { 172.dp.toPx() }, with(density) { 216.dp.toPx() })
        val r3Px = (maxSpanPx * 0.95f).coerceIn(with(density) { 236.dp.toPx() }, with(density) { 292.dp.toPx() })

        fun polarPos(origin: Offset, radius: Float, angleDeg: Float): Offset {
            val rad = angleDeg * (PI / 180.0)
            return Offset(
                x = origin.x + (cos(rad) * radius).toFloat(),
                y = origin.y + (sin(rad) * radius).toFloat(),
            )
        }

        // 点击空白处收起多级环形菜单
        if (menuOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.24f * l1Progress.coerceIn(0f, 1f)))
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {
                        collapseAll()
                    },
            )
        }

        val activeL1Orb = l1Specs.firstOrNull { it.active }
        val activeL1Center = activeL1Orb?.let { polarPos(anchorCenter, r1Px * l1Progress, it.angleDeg) } ?: anchorCenter
        val activeL2Orb = l2Specs.firstOrNull { it.active && it.hasChildren }
        val activeL2Center = activeL2Orb?.let {
            val target = polarPos(anchorCenter, r2Px, it.angleDeg)
            Offset(
                activeL1Center.x + (target.x - activeL1Center.x) * l2Progress,
                activeL1Center.y + (target.y - activeL1Center.y) * l2Progress,
            )
        } ?: activeL1Center

        // 黏性水桥画布：在角落主球 -> 一级球 -> 二级球 -> 三级球之间实时渲染凹面液颈
        if (l1Progress > 0.02f) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val anchorR = (anchorSize.toPx() * 0.48f)
                val orbR = (orbSize.toPx() * 0.48f)
                val bridgeTint = Color(0xD6181B26)
                val accentBridgeTint = palette.textAccent.copy(alpha = 0.44f)

                l1Specs.forEach { orb ->
                    val pos = polarPos(anchorCenter, r1Px * l1Progress, orb.angleDeg)
                    drawMetaballBridge(
                        center1 = anchorCenter,
                        radius1 = anchorR,
                        center2 = pos,
                        radius2 = orbR * l1Progress.coerceIn(0.2f, 1f),
                        color = if (orb.active) accentBridgeTint else bridgeTint,
                        maxDistanceFactor = 3.2f,
                    )
                }

                if (l2Progress > 0.02f && l2Specs.isNotEmpty()) {
                    l2Specs.forEach { orb ->
                        val target = polarPos(anchorCenter, r2Px, orb.angleDeg)
                        val pos = Offset(
                            activeL1Center.x + (target.x - activeL1Center.x) * l2Progress,
                            activeL1Center.y + (target.y - activeL1Center.y) * l2Progress,
                        )
                        drawMetaballBridge(
                            center1 = activeL1Center,
                            radius1 = orbR,
                            center2 = pos,
                            radius2 = orbR * l2Progress.coerceIn(0.2f, 1f),
                            color = if (orb.active) accentBridgeTint else bridgeTint,
                            maxDistanceFactor = 3.4f,
                        )
                    }
                }

                if (l3Progress > 0.02f && l3Specs.isNotEmpty()) {
                    l3Specs.forEach { orb ->
                        val target = polarPos(anchorCenter, r3Px, orb.angleDeg)
                        val pos = Offset(
                            activeL2Center.x + (target.x - activeL2Center.x) * l3Progress,
                            activeL2Center.y + (target.y - activeL2Center.y) * l3Progress,
                        )
                        drawMetaballBridge(
                            center1 = activeL2Center,
                            radius1 = orbR,
                            center2 = pos,
                            radius2 = orbR * l3Progress.coerceIn(0.2f, 1f),
                            color = accentBridgeTint,
                            maxDistanceFactor = 3.4f,
                        )
                    }
                }
            }
        }

        // 第三级圆球层
        if (l3Progress > 0.04f && l3Specs.isNotEmpty()) {
            l3Specs.forEach { orb ->
                val target = polarPos(anchorCenter, r3Px, orb.angleDeg)
                val pos = Offset(
                    activeL2Center.x + (target.x - activeL2Center.x) * l3Progress,
                    activeL2Center.y + (target.y - activeL2Center.y) * l3Progress,
                )
                RadialGooeyOrbItem(
                    spec = orb,
                    centerPx = pos,
                    orbSize = 44.dp,
                    progress = l3Progress,
                    palette = palette,
                )
            }
        }

        // 第二级圆球层
        if (l2Progress > 0.04f && l2Specs.isNotEmpty()) {
            l2Specs.forEach { orb ->
                val target = polarPos(anchorCenter, r2Px, orb.angleDeg)
                val pos = Offset(
                    activeL1Center.x + (target.x - activeL1Center.x) * l2Progress,
                    activeL1Center.y + (target.y - activeL1Center.y) * l2Progress,
                )
                RadialGooeyOrbItem(
                    spec = orb,
                    centerPx = pos,
                    orbSize = orbSize,
                    progress = l2Progress,
                    palette = palette,
                )
            }
        }

        // 第一级圆球层
        if (l1Progress > 0.04f) {
            l1Specs.forEach { orb ->
                val pos = polarPos(anchorCenter, r1Px * l1Progress, orb.angleDeg)
                RadialGooeyOrbItem(
                    spec = orb,
                    centerPx = pos,
                    orbSize = orbSize,
                    progress = l1Progress,
                    palette = palette,
                )
            }
        }

        // 角落唯一三点触发主球（参考 Windows 端极简三点设计）
        Box(
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = marginTop, end = marginEnd)
                .size(anchorSize)
                .iosLiquidGlass(
                    cornerRadius = 99.dp,
                    tintAlpha = 0.56f,
                    elevation = 12.dp,
                    isLight = false,
                )
                .clip(CircleShape)
                .background(if (menuOpen) palette.textAccent.copy(alpha = 0.24f) else Color(0x8A151822))
                .border(0.8.dp, if (menuOpen) palette.textAccent.copy(alpha = 0.55f) else palette.orbBorder, CircleShape)
                .semantics { contentDescription = if (menuOpen) "关闭歌词菜单" else "歌词更多菜单" }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) {
                    if (menuOpen) {
                        collapseAll()
                    } else {
                        activeL1 = null
                        activeL2 = null
                        onMenuOpenChange(true)
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = if (menuOpen) CodaSfGlyph.Close else CodaSfGlyph.More,
                tint = Color.White,
                size = if (menuOpen) 16.dp else 20.dp,
                modifier = Modifier.graphicsLayer { rotationZ = l1Progress * 90f },
            )
        }
    }
}

@Composable
private fun RadialGooeyOrbItem(
    spec: RadialOrbSpec,
    centerPx: Offset,
    orbSize: Dp,
    progress: Float,
    palette: NowPlayingAccentPalette,
) {
    val density = LocalDensity.current
    val columnWidth = orbSize + 16.dp
    val halfW = with(density) { (columnWidth * 0.5f).toPx() }
    val halfH = with(density) { (orbSize * 0.5f).toPx() }
    val clamped = progress.coerceIn(0f, 1f)
    val scale = 0.45f + 0.55f * clamped

    Column(
        modifier = Modifier
            .offset { IntOffset((centerPx.x - halfW).roundToInt(), (centerPx.y - halfH).roundToInt()) }
            .width(columnWidth)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                alpha = clamped
            },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(orbSize)
                .iosLiquidGlass(
                    cornerRadius = 99.dp,
                    tintAlpha = if (spec.active) 0.62f else 0.52f,
                    elevation = 10.dp,
                    isLight = false,
                )
                .clip(CircleShape)
                .background(if (spec.active) palette.textAccent.copy(alpha = 0.28f) else Color(0xA6161924))
                .border(
                    width = if (spec.active) 1.dp else 0.75.dp,
                    color = if (spec.active) palette.textAccent.copy(alpha = 0.72f) else Color.White.copy(alpha = 0.18f),
                    shape = CircleShape,
                )
                .semantics { contentDescription = spec.label }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    enabled = clamped > 0.5f,
                    onClick = spec.onClick,
                ),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = spec.glyph,
                tint = spec.tintOverride ?: if (spec.active) palette.textAccent else Color.White.copy(alpha = 0.94f),
                size = 18.dp,
            )
        }
        Text(
            text = spec.label,
            color = if (spec.active) palette.textAccent else Color.White.copy(alpha = 0.90f),
            fontSize = 10.sp,
            fontWeight = if (spec.active) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier
                .padding(top = 3.dp)
                .clip(IosSquircleShape(99.dp))
                .background(Color.Black.copy(alpha = 0.44f))
                .padding(horizontal = 6.dp, vertical = 1.dp),
        )
    }
}
