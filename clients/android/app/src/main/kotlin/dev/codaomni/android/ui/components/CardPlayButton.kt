// Android 卡片液态玻璃悬浮播放钮（含正在播放三柱律动均衡声波）与居中 3 秒液态玻璃轻提示组件。

package dev.codaomni.android.ui.components

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/** Apple Music 风格无矩形灰框的弹性按压点击修饰符：去除默认方框水波纹，按压平滑微缩弹回。 */
fun Modifier.iosTactileClickable(
    enabled: Boolean = true,
    pressedScale: Float = 0.95f,
    onClick: () -> Unit,
): Modifier = composed {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scaleState = animateFloatAsState(
        targetValue = if (pressed && enabled) pressedScale else 1f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 500f),
        visibilityThreshold = 0.001f,
        label = "iosTactileScale",
    )
    this
        .graphicsLayer {
            val s = scaleState.value
            scaleX = s
            scaleY = s
        }
        .clickable(
            interactionSource = interaction,
            indication = null,
            enabled = enabled,
            onClick = onClick,
        )
}

/** 歌单与精选卡片右下角液态玻璃播放钮：播放中展示三柱律动声波，非播放态展示播放三角，前景墨色随深浅玻璃参数自动切换。 */
@Composable
fun CardPlayOrbButton(
    isPlayingActive: Boolean,
    isLight: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val hovered by interaction.collectIsHoveredAsState()
    val targetScale = when {
        pressed -> 0.90f
        hovered -> 1.12f
        else -> 1f
    }
    val scaleState = animateFloatAsState(
        targetValue = targetScale,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.001f,
        label = "cardPlayOrbScale",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                val s = scaleState.value
                scaleX = s
                scaleY = s
            }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (isLight) 0.80f else 0.62f,
                elevation = if (isLight) 8.dp else 10.dp,
                isLight = isLight,
            )
            .hoverable(interactionSource = interaction)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (isPlayingActive) {
            AnimatedEqualizerWave(color = spec.foregroundInk)
        } else {
            CodaSfIcon(
                glyph = CodaSfGlyph.Play,
                contentDescription = "播放",
                tint = spec.foregroundInk,
                size = size * 0.46f,
            )
        }
    }
}

/** 正在播放三柱律动均衡声波动画（60fps 纯 Canvas 绘制，与 Windows 旗舰版 draw_wave_indicator 1:1 对齐；暂停态稳定定格三柱）。 */
@Composable
fun AnimatedEqualizerWave(
    color: Color,
    modifier: Modifier = Modifier,
    size: Dp = 14.dp,
    animated: Boolean = true,
) {
    val live = animated && LocalMotion.current
    val transition = if (live) rememberInfiniteTransition(label = "cardEqWave") else null
    val bar1State = transition?.animateFloat(
        initialValue = 0.30f,
        targetValue = 1.00f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 390, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "eqBar1",
    )
    val bar2State = transition?.animateFloat(
        initialValue = 0.96f,
        targetValue = 0.42f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 320, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "eqBar2",
    )
    val bar3State = transition?.animateFloat(
        initialValue = 0.26f,
        targetValue = 0.92f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 430, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "eqBar3",
    )

    Canvas(modifier = modifier.size(size)) {
        val barWidth = this.size.width * 0.22f
        val gap = (this.size.width - barWidth * 3f) / 2f
        val corner = CornerRadius(barWidth * 0.5f, barWidth * 0.5f)
        val ratios = if (live) {
            floatArrayOf(bar1State!!.value, bar2State!!.value, bar3State!!.value)
        } else {
            floatArrayOf(0.42f, 0.78f, 0.52f)
        }
        for (i in 0..2) {
            val h = (this.size.height * ratios[i]).coerceAtLeast(barWidth)
            drawRoundRect(
                color = color,
                topLeft = Offset(i * (barWidth + gap), this.size.height - h),
                size = Size(barWidth, h),
                cornerRadius = corner,
            )
        }
    }
}

/** 居中 3 秒自动消失的液态玻璃轻提示（复用统一 iosLiquidGlass 与深浅双套光学参数）。 */
@Composable
fun CenterLiquidToast(
    message: String?,
    toastId: Int,
    isLight: Boolean,
    modifier: Modifier = Modifier,
    onDismissed: () -> Unit = {},
) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(toastId) {
        if (toastId > 0 && !message.isNullOrBlank()) {
            visible = true
            delay(3_000L)
            visible = false
            onDismissed()
        } else {
            visible = false
        }
    }

    val spec = LiquidGlassSpec.of(isLight)
    AnimatedVisibility(
        visible = visible && !message.isNullOrBlank(),
        modifier = modifier,
        enter = fadeIn(tween(200)) + scaleIn(
            initialScale = 0.92f,
            animationSpec = spring(dampingRatio = 0.72f, stiffness = 420f),
        ),
        exit = fadeOut(tween(220)) + scaleOut(
            targetScale = 0.96f,
            animationSpec = tween(220),
        ),
    ) {
        Row(
            modifier = Modifier
                .widthIn(min = 148.dp, max = 320.dp)
                .iosLiquidGlass(
                    cornerRadius = 22.dp,
                    tintAlpha = if (isLight) 0.86f else 0.78f,
                    elevation = 18.dp,
                    isLight = isLight,
                )
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(26.dp)
                    .clip(CircleShape)
                    .background(if (isLight) Color(0x10141518) else Color(0x1AFFFFFF)),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = spec.foregroundInk,
                    size = 13.5.dp,
                )
            }
            Text(
                text = message.orEmpty(),
                color = spec.foregroundInk,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
