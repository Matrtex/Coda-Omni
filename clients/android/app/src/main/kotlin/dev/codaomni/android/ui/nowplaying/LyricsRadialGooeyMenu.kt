// 歌词页右下角极简液态玻璃独立圆球菜单：点击后从右向左依次错峰弹出 3 颗独立清透液态玻璃球（播放/暂停、下一首、译文/歌词微调），严格复用播放胶囊同一套光学材质。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.drawSoftCapsuleAmbientShadow
import dev.codaomni.android.ui.components.iosLiquidGlass

/** 歌词页右下角横向错峰独立玻璃球布局规格（严格 3 颗高频核心球 + 1 颗触发球，确保窄屏与常规屏零重叠、零裁切）。 */
internal data class LyricsOrbRowMetrics(
    val orbSizeDp: Float,
    val orbGapDp: Float,
)

internal fun computeLyricsOrbRowMetrics(maxWidthDp: Float): LyricsOrbRowMetrics =
    if (maxWidthDp < 340f) {
        LyricsOrbRowMetrics(orbSizeDp = 42f, orbGapDp = 9f)
    } else {
        LyricsOrbRowMetrics(orbSizeDp = 46f, orbGapDp = 12f)
    }

/** 歌词沉浸态右下角极简液态玻璃独立圆球菜单：从右向左逐个错峰弹出 3 颗核心球（播放/暂停、下一首、歌词译文/微调），入场随 entryProgress 轻柔浮现。 */
@Composable
internal fun LyricsRadialGooeyMenu(
    menuOpen: Boolean,
    onMenuOpenChange: (Boolean) -> Unit,
    palette: NowPlayingAccentPalette,
    isPlaying: Boolean,
    hasTranslation: Boolean,
    showTranslation: Boolean,
    lyricOffsetMs: Long,
    entryProgress: Float = 1f,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onToggleTranslation: () -> Unit,
    onAdjustLyricOffset: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    var lyricTweakOpen by remember { mutableStateOf(false) }

    LaunchedEffect(menuOpen) {
        if (!menuOpen) lyricTweakOpen = false
    }

    fun collapseAll() {
        lyricTweakOpen = false
        onMenuOpenChange(false)
    }

    val openProgress by animateFloatAsState(
        targetValue = if (menuOpen) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.76f, stiffness = 290f),
        visibilityThreshold = 0.001f,
        label = "lyricsOrbRowOpen",
    )
    val tweakProgress by animateFloatAsState(
        targetValue = if (menuOpen && lyricTweakOpen) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 340f),
        visibilityThreshold = 0.001f,
        label = "lyricsTweakRowOpen",
    )

    BoxWithConstraints(modifier = modifier.fillMaxSize().safeDrawingPadding()) {
        val metrics = remember(maxWidth) { computeLyricsOrbRowMetrics(maxWidth.value) }
        val orbSize = metrics.orbSizeDp.dp
        val orbGap = metrics.orbGapDp.dp
        // 右侧与 NowPlayingScreen 24dp 网格线严格齐平，底部在安全区内留 22dp 呼吸边距，优雅稳重
        val marginEnd = 24.dp
        val marginBottom = 22.dp
        val ep = entryProgress.coerceIn(0f, 1f)

        // 透明点击外部收起层（绝不对歌词页加全屏发黑遮罩）
        if (menuOpen) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) { collapseAll() },
            )
        }

        Column(
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .padding(end = marginEnd, bottom = marginBottom),
            horizontalAlignment = Alignment.End,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // 极简歌词微调浮动球行（仅点击最左「歌词」球后在其上方独立弹出：译文切换 / -0.5s / +0.5s，零三级嵌套）
            if (tweakProgress > 0.03f) {
                val tp = tweakProgress.coerceIn(0f, 1f)
                val risePx = with(density) { (1f - tp) * 18.dp.toPx() }
                Row(
                    modifier = Modifier.graphicsLayer {
                        alpha = tp
                        translationY = risePx
                    },
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (hasTranslation) {
                        StandaloneLiquidMicroPill(
                            label = "译文",
                            glyph = CodaSfGlyph.Translate,
                            contentDescription = "译文",
                            active = showTranslation,
                            enabled = tp > 0.45f,
                            palette = palette,
                            onClick = onToggleTranslation,
                        )
                    }
                    StandaloneLiquidMicroPill(
                        label = "-0.5s",
                        glyph = null,
                        contentDescription = "-0.5s",
                        active = false,
                        enabled = tp > 0.45f,
                        palette = palette,
                        onClick = { onAdjustLyricOffset(-500L) },
                    )
                    if (lyricOffsetMs != 0L) {
                        StandaloneLiquidMicroPill(
                            label = "%.1fs".format(lyricOffsetMs / 1000.0),
                            glyph = null,
                            contentDescription = "重置歌词偏移",
                            active = true,
                            enabled = tp > 0.45f,
                            palette = palette,
                            onClick = { onAdjustLyricOffset(-lyricOffsetMs) },
                        )
                    }
                    StandaloneLiquidMicroPill(
                        label = "+0.5s",
                        glyph = null,
                        contentDescription = "+0.5s",
                        active = false,
                        enabled = tp > 0.45f,
                        palette = palette,
                        onClick = { onAdjustLyricOffset(500L) },
                    )
                }
            }

            // 底部横向独立液态玻璃球排：从右向左逐个错峰弹出（左：歌词微调 · 中：下一首 · 右：播放/暂停 · 最右：触发球）
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(orbGap),
            ) {
                val p = openProgress.coerceIn(0f, 1f)
                if (p > 0.02f) {
                    val stepPx = with(density) { (orbSize + orbGap).toPx() }
                    // 顺序：最靠近触发球的「播放/暂停」最先弹出，其次「下一首」，最后「歌词」
                    val playReveal = (p / 0.72f).coerceIn(0f, 1f)
                    val nextReveal = ((p - 0.14f) / 0.72f).coerceIn(0f, 1f)
                    val lyricReveal = ((p - 0.28f) / 0.72f).coerceIn(0f, 1f)

                    // 3. 最左侧：译文/歌词微调独立玻璃球
                    StandaloneLiquidGlassOrb(
                        glyph = if (hasTranslation) CodaSfGlyph.Translate else CodaSfGlyph.Sliders,
                        contentDescription = "歌词",
                        orbSize = orbSize,
                        iconSize = 18.dp,
                        active = lyricTweakOpen || (hasTranslation && showTranslation) || lyricOffsetMs != 0L,
                        reveal = lyricReveal,
                        slideFromRightPx = (1f - lyricReveal) * stepPx * 2.2f,
                        enabled = p > 0.45f,
                        palette = palette,
                        onClick = { lyricTweakOpen = !lyricTweakOpen },
                    )

                    // 2. 中间：下一首独立玻璃球（一键直接切歌）
                    StandaloneLiquidGlassOrb(
                        glyph = CodaSfGlyph.Forward,
                        contentDescription = "下一首",
                        orbSize = orbSize,
                        iconSize = 18.5.dp,
                        active = false,
                        reveal = nextReveal,
                        slideFromRightPx = (1f - nextReveal) * stepPx * 1.5f,
                        enabled = p > 0.45f,
                        palette = palette,
                        onClick = onNext,
                    )

                    // 1. 紧邻触发球：播放/暂停独立玻璃球（一键直接切换播放/暂停）
                    StandaloneLiquidGlassOrb(
                        glyph = if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                        contentDescription = if (isPlaying) "暂停" else "播放",
                        orbSize = orbSize,
                        iconSize = 19.dp,
                        active = isPlaying,
                        reveal = playReveal,
                        slideFromRightPx = (1f - playReveal) * stepPx * 0.9f,
                        enabled = p > 0.45f,
                        palette = palette,
                        onClick = onTogglePlay,
                    )
                }

                // 最右侧唯一触发主球（严格复用播放胶囊清透液态玻璃材质）
                val triggerInteraction = remember { MutableInteractionSource() }
                val triggerPressed by triggerInteraction.collectIsPressedAsState()
                val triggerScaleState = animateFloatAsState(
                    targetValue = if (triggerPressed) 1.07f else 1f,
                    animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
                    visibilityThreshold = 0.001f,
                    label = "lyricsTriggerScale",
                )
                val triggerGlowState = animateFloatAsState(
                    targetValue = if (triggerPressed) 1f else 0f,
                    animationSpec = spring(dampingRatio = 0.82f, stiffness = 420f),
                    visibilityThreshold = 0.001f,
                    label = "lyricsTriggerGlow",
                )
                Box(
                    modifier = Modifier
                        .size(orbSize)
                        .graphicsLayer {
                            alpha = ep
                            val s = (0.84f + 0.16f * ep) * triggerScaleState.value
                            scaleX = s
                            scaleY = s
                            translationY = with(density) { (1f - ep) * 6.dp.toPx() }
                        }
                        .drawBehind {
                            drawSoftCapsuleAmbientShadow(
                                left = 0f,
                                top = 0f,
                                width = size.width,
                                height = size.height,
                                cornerRadius = size.minDimension * 0.5f,
                                isLight = false,
                            )
                        }
                        .iosLiquidGlass(
                            cornerRadius = 99.dp,
                            tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                            elevation = 10.dp,
                            isLight = false,
                            blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                            pressGlowProvider = { triggerGlowState.value },
                        )
                        .drawWithContent {
                            if (menuOpen) {
                                drawCircle(
                                    brush = Brush.radialGradient(
                                        colors = listOf(palette.textAccent.copy(alpha = 0.22f), Color.Transparent),
                                    ),
                                    radius = this.size.minDimension * 0.46f,
                                )
                            }
                            drawContent()
                        }
                        .semantics { contentDescription = if (menuOpen) "关闭歌词菜单" else "歌词更多菜单" }
                        .clickable(
                            interactionSource = triggerInteraction,
                            indication = null,
                            enabled = ep > 0.55f,
                        ) {
                            if (menuOpen) {
                                collapseAll()
                            } else {
                                lyricTweakOpen = false
                                onMenuOpenChange(true)
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    CodaSfIcon(
                        glyph = if (menuOpen) CodaSfGlyph.Close else CodaSfGlyph.More,
                        tint = Color.White.copy(alpha = 0.96f),
                        size = if (menuOpen) 16.dp else 19.dp,
                        modifier = Modifier.graphicsLayer { rotationZ = openProgress * 90f },
                    )
                }
            }
        }
    }
}

/** 单个独立悬浮液态玻璃圆球：与播放胶囊严格共用同一套光学折射参数，自带呼吸间距与弹性按压。 */
@Composable
private fun StandaloneLiquidGlassOrb(
    glyph: CodaSfGlyph,
    contentDescription: String,
    orbSize: Dp,
    iconSize: Dp,
    active: Boolean,
    reveal: Float,
    slideFromRightPx: Float,
    enabled: Boolean,
    palette: NowPlayingAccentPalette,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val pressScale by animateFloatAsState(
        targetValue = if (pressed) 1.07f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.001f,
        label = "standaloneOrbScale_$contentDescription",
    )
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "standaloneOrbGlow_$contentDescription",
    )
    val tint = if (active) palette.textAccent else Color.White.copy(alpha = 0.95f)

    Box(
        modifier = Modifier
            .size(orbSize)
            .graphicsLayer {
                alpha = reveal
                val s = (0.56f + 0.44f * reveal) * pressScale
                scaleX = s
                scaleY = s
                translationX = slideFromRightPx
            }
            .drawBehind {
                drawSoftCapsuleAmbientShadow(
                    left = 0f,
                    top = 0f,
                    width = size.width,
                    height = size.height,
                    cornerRadius = size.minDimension * 0.5f,
                    isLight = false,
                )
            }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                elevation = 10.dp,
                isLight = false,
                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                pressGlowProvider = { pressGlowState.value },
            )
            .drawWithContent {
                if (active) {
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(palette.textAccent.copy(alpha = 0.22f), Color.Transparent),
                        ),
                        radius = this.size.minDimension * 0.46f,
                    )
                }
                drawContent()
            }
            .semantics { this.contentDescription = contentDescription }
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled && reveal > 0.45f,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        CodaSfIcon(glyph = glyph, tint = tint, size = iconSize)
    }
}

/** 独立液态玻璃微胶囊（用于歌词微调：译文 / -0.5s / +0.5s），严格复用播放胶囊清透液态玻璃材质。 */
@Composable
private fun StandaloneLiquidMicroPill(
    label: String,
    glyph: CodaSfGlyph?,
    contentDescription: String,
    active: Boolean,
    enabled: Boolean,
    palette: NowPlayingAccentPalette,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val pressScale by animateFloatAsState(
        targetValue = if (pressed) 0.94f else 1f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 460f),
        visibilityThreshold = 0.001f,
        label = "microPillScale_$contentDescription",
    )
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "microPillGlow_$contentDescription",
    )
    val tint = if (active) palette.textAccent else Color.White.copy(alpha = 0.95f)

    Row(
        modifier = Modifier
            .height(36.dp)
            .graphicsLayer {
                scaleX = pressScale
                scaleY = pressScale
            }
            .drawBehind {
                drawSoftCapsuleAmbientShadow(
                    left = 0f,
                    top = 0f,
                    width = size.width,
                    height = size.height,
                    cornerRadius = size.height * 0.5f,
                    isLight = false,
                )
            }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                elevation = 10.dp,
                isLight = false,
                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                pressGlowProvider = { pressGlowState.value },
            )
            .drawWithContent {
                if (active) {
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(palette.textAccent.copy(alpha = 0.20f), Color.Transparent),
                        ),
                        radius = this.size.maxDimension * 0.52f,
                    )
                }
                drawContent()
            }
            .semantics { this.contentDescription = contentDescription }
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                onClick = onClick,
            )
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (glyph != null) {
            CodaSfIcon(glyph = glyph, tint = tint, size = 14.dp)
        }
        Text(
            text = label,
            color = tint,
            fontSize = 12.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
        )
    }
}
