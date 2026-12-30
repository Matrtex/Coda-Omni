// 基于 Apache-2.0 开源引擎 kyant0/backdrop 与 kyant0/capsule 的 iOS 27 亮白液态玻璃统一封装。

package dev.codaomni.android.ui.components

import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.LayerBackdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.effects.vibrancy
import com.kyant.backdrop.highlight.Highlight
import com.kyant.backdrop.highlight.HighlightStyle
import com.kyant.backdrop.shadow.Shadow
import com.kyant.capsule.ContinuousCapsule
import com.kyant.capsule.ContinuousRoundedRectangle

/** 仅向顶层悬浮液态玻璃浮层暴露的单一共享 Backdrop 宿主（滚动列表项内恒为 null，彻底规避多采样卡顿）。 */
internal val LocalKyantBackdrop = staticCompositionLocalOf<LayerBackdrop?> { null }

/** iOS 26/27 Apple Music 清透液态玻璃光学配方常数，由底栏、播放胶囊与静态浮层唯一共享。 */
internal object Ios27GlassOptics {
    val DockBlurDp: Dp = 6.dp
    val DockRefractionHeightDp: Dp = 20.dp
    val DockRefractionAmountDp: Dp = 24.dp

    val MiniPlayerBlurDp: Dp = 6.dp
    val MiniPlayerRefractionHeightDp: Dp = 14.dp
    val MiniPlayerRefractionAmountDp: Dp = 18.dp

    fun blurDp(isLight: Boolean): Dp = if (isLight) 6.dp else 7.dp
    fun refractionHeightDp(isLight: Boolean): Dp = if (isLight) 16.dp else 15.dp
    fun refractionAmountDp(isLight: Boolean): Dp = if (isLight) 20.dp else 19.dp

    fun dockSurfaceColor(isLight: Boolean): Color = if (isLight) {
        Color(0xFFFAFAFA).copy(alpha = 0.24f)
    } else {
        Color(0xFF141418).copy(alpha = 0.34f)
    }

    fun miniPlayerSurfaceColor(isLight: Boolean): Color = if (isLight) {
        Color(0xFFFFFFFF).copy(alpha = 0.34f)
    } else {
        Color(0xFF18181E).copy(alpha = 0.40f)
    }

    fun surfaceVeilColor(isLight: Boolean, alphaOverride: Float? = null): Color = if (isLight) {
        Color(0xFFFAFAFA).copy(alpha = (alphaOverride ?: 0.24f).coerceIn(0.16f, 0.45f))
    } else {
        Color(0xFF141418).copy(alpha = (alphaOverride ?: 0.34f).coerceIn(0.22f, 0.55f))
    }

    fun highlight(isLight: Boolean): Highlight = if (isLight) {
        Highlight.Default
    } else {
        Highlight(
            width = 0.65.dp,
            blurRadius = 0.5.dp,
            alpha = 0.32f,
            style = HighlightStyle.Default(
                color = Color.White.copy(alpha = 0.38f),
                angle = 45f,
                falloff = 1.3f,
            ),
        )
    }

    fun shadow(isLight: Boolean, elevation: Dp): Shadow {
        val radius = (elevation * 0.65f).coerceIn(4.dp, 10.dp)
        return if (isLight) {
            Shadow(
                radius = radius,
                offset = DpOffset(0.dp, 6.dp),
                color = Color.Black.copy(alpha = 0.05f),
            )
        } else {
            Shadow(
                radius = (radius + 4.dp).coerceAtMost(16.dp),
                offset = DpOffset(0.dp, 6.dp),
                color = Color.Black.copy(alpha = 0.28f),
            )
        }
    }
}

/** 统一返回 Apple G2 连续曲率胶囊或圆角矩形形状（由 kyant0/capsule 提供）。 */
@Composable
internal fun rememberContinuousGlassShape(cornerRadius: Dp) = remember(cornerRadius) {
    if (cornerRadius >= 48.dp) ContinuousCapsule else ContinuousRoundedRectangle(cornerRadius)
}

/**
 * 统一 iOS 26/27 清透液态玻璃修饰符：
 * - API 31+ 且处于顶层共享 Backdrop 下：走 kyant0/backdrop 的 vibrancy + 轻度 blur + AGSL lens 实时折射与 Highlight.Default；
 * - API < 31 / 省电模式 / 列表内部：平滑回落至干净亮白磨砂或通透黑曜渐变，绝不发灰发脏。
 */
internal fun Modifier.kyantLiquidGlass(
    cornerRadius: Dp = 99.dp,
    isLight: Boolean = false,
    elevation: Dp = 8.dp,
    surfaceAlpha: Float? = null,
    surfaceColor: Color? = null,
    blurDp: Dp? = null,
    refractionHeight: Dp? = null,
    refractionAmount: Dp? = null,
    chromaticAberration: Boolean = false,
    pressGlowProvider: (() -> Float)? = null,
    pressGlow: Float = 0f,
    compactControl: Boolean = false,
): Modifier = composed {
    val spec = LiquidGlassSpec.of(isLight)
    val shape = rememberContinuousGlassShape(cornerRadius)
    val backdrop = LocalKyantBackdrop.current.takeIf { LocalMotion.current }

    if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        val veilColor = surfaceColor ?: Ios27GlassOptics.surfaceVeilColor(isLight, surfaceAlpha)
        val effectiveBlur = blurDp ?: Ios27GlassOptics.blurDp(isLight)
        val effectiveRefractionHeight = refractionHeight ?: Ios27GlassOptics.refractionHeightDp(isLight)
        val effectiveRefractionAmount = refractionAmount ?: Ios27GlassOptics.refractionAmountDp(isLight)
        val highlightSpec = remember(isLight) { Ios27GlassOptics.highlight(isLight) }
        val shadowSpec = remember(isLight, elevation) { Ios27GlassOptics.shadow(isLight, elevation) }
        this.drawBackdrop(
            backdrop = backdrop,
            shape = { shape },
            effects = {
                vibrancy()
                blur(effectiveBlur.toPx())
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    val minDim = minOf(size.width, size.height)
                    val maxSafe = (minDim * 0.48f).coerceAtLeast(1f)
                    lens(
                        refractionHeight = effectiveRefractionHeight.toPx().coerceAtMost(maxSafe),
                        refractionAmount = effectiveRefractionAmount.toPx().coerceAtMost(maxSafe * 1.25f),
                        depthEffect = false,
                        chromaticAberration = chromaticAberration,
                    )
                }
            },
            highlight = { highlightSpec },
            shadow = { shadowSpec },
            innerShadow = { null },
            onDrawSurface = {
                drawRect(veilColor)
                val glow = (pressGlowProvider?.invoke() ?: pressGlow).coerceIn(0f, 1f)
                if (glow > 0.01f) {
                    drawRect(Color.White.copy(alpha = glow * if (isLight) 0.16f else 0.12f))
                }
            },
        )
    } else {
        val fallbackShape = remember(cornerRadius) { IosSquircleShape(cornerRadius) }
        this
            .shadow(
                elevation = if (isLight) (elevation * 0.55f).coerceAtMost(8.dp) else elevation,
                shape = fallbackShape,
                clip = false,
                ambientColor = if (isLight) Color.Black.copy(alpha = 0.09f) else spec.shadowColor,
                spotColor = if (isLight) Color.Black.copy(alpha = 0.11f) else spec.shadowColor,
            )
            .clip(fallbackShape)
            .drawBehind {
                val glow = (pressGlowProvider?.invoke() ?: pressGlow).coerceIn(0f, 1f)
                drawCleanFrostedFallback(
                    spec = spec,
                    cornerRadiusPx = minOf(cornerRadius.toPx(), size.minDimension * 0.5f),
                    pressGlow = glow,
                    compactControl = compactControl,
                )
            }
    }
}

/** API < 31、省电模式及无背景取景容器的干净亮白/黑曜磨砂回落，杜绝浅色发灰发脏。 */
internal fun DrawScope.drawCleanFrostedFallback(
    spec: LiquidGlassSpec,
    cornerRadiusPx: Float,
    pressGlow: Float = 0f,
    compactControl: Boolean = false,
) {
    val corner = CornerRadius(cornerRadiusPx, cornerRadiusPx)
    if (spec.isLight) {
        drawRoundRect(
            brush = Brush.verticalGradient(
                0f to Color(0xFAFFFFFF),
                0.55f to Color(0xF5FCFDFF),
                1f to Color(0xF0F5F7FB),
            ),
            cornerRadius = corner,
        )
        val strokePx = if (compactControl) 0.75.dp.toPx() else 0.65.dp.toPx()
        val inset = strokePx * 0.5f
        drawRoundRect(
            brush = Brush.verticalGradient(
                0f to Color.White.copy(alpha = 0.92f),
                0.45f to Color.Black.copy(alpha = 0.055f),
                1f to Color.Black.copy(alpha = 0.075f),
            ),
            topLeft = Offset(inset, inset),
            size = Size((size.width - strokePx).coerceAtLeast(1f), (size.height - strokePx).coerceAtLeast(1f)),
            cornerRadius = CornerRadius((cornerRadiusPx - inset).coerceAtLeast(0f)),
            style = Stroke(strokePx),
        )
    } else {
        drawRoundRect(
            brush = Brush.verticalGradient(
                0f to Color(0xE8181A22),
                1f to Color(0xE0101219),
            ),
            cornerRadius = corner,
        )
        val strokePx = 0.6.dp.toPx()
        val inset = strokePx * 0.5f
        drawRoundRect(
            brush = Brush.verticalGradient(
                0f to Color.White.copy(alpha = 0.14f),
                0.5f to Color.White.copy(alpha = 0.04f),
                1f to Color.White.copy(alpha = 0.08f),
            ),
            topLeft = Offset(inset, inset),
            size = Size((size.width - strokePx).coerceAtLeast(1f), (size.height - strokePx).coerceAtLeast(1f)),
            cornerRadius = CornerRadius((cornerRadiusPx - inset).coerceAtLeast(0f)),
            style = Stroke(strokePx),
        )
    }
    if (pressGlow > 0.01f) {
        drawRoundRect(
            color = Color.White.copy(alpha = pressGlow * if (spec.isLight) 0.22f else 0.14f),
            cornerRadius = corner,
        )
    }
}
