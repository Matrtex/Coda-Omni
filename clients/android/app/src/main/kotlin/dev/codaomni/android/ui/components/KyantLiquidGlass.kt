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

/** iOS 27 亮白与通透黑曜双模式光学配方常数，由底栏、播放胶囊与静态浮层唯一共享。 */
internal object Ios27GlassOptics {
    fun blurDp(isLight: Boolean): Dp = if (isLight) 10.dp else 14.dp
    fun refractionHeightDp(isLight: Boolean): Dp = if (isLight) 14.dp else 13.dp
    fun refractionAmountDp(isLight: Boolean): Dp = if (isLight) 20.dp else 18.dp
    fun surfaceVeilColor(isLight: Boolean, alphaOverride: Float? = null): Color = if (isLight) {
        Color(0xFFFDFDFF).copy(alpha = (alphaOverride ?: 0.68f).coerceIn(0.56f, 0.84f))
    } else {
        Color(0xFF14161E).copy(alpha = (alphaOverride ?: 0.56f).coerceIn(0.42f, 0.78f))
    }

    fun highlight(isLight: Boolean): Highlight = if (isLight) {
        Highlight(
            width = 0.8.dp,
            blurRadius = 0.45.dp,
            alpha = 0.94f,
            style = HighlightStyle.Default(
                color = Color.White.copy(alpha = 0.96f),
                angle = 45f,
                falloff = 1.15f,
            ),
        )
    } else {
        Highlight(
            width = 0.65.dp,
            blurRadius = 0.5.dp,
            alpha = 0.28f,
            style = HighlightStyle.Default(
                color = Color.White.copy(alpha = 0.36f),
                angle = 45f,
                falloff = 1.35f,
            ),
        )
    }

    fun shadow(isLight: Boolean, elevation: Dp): Shadow {
        val radius = (elevation * 1.45f).coerceIn(10.dp, 26.dp)
        return if (isLight) {
            Shadow(
                radius = radius,
                offset = DpOffset(0.dp, 4.5.dp),
                color = Color.Black.copy(alpha = 0.085f),
            )
        } else {
            Shadow(
                radius = (radius + 4.dp).coerceAtMost(28.dp),
                offset = DpOffset(0.dp, 6.dp),
                color = Color.Black.copy(alpha = 0.38f),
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
 * 统一 iOS 27 亮白/黑曜液态玻璃修饰符：
 * - API 31+ 且处于顶层共享 Backdrop 下：走 kyant0/backdrop 的 vibrancy + blur + AGSL lens 实时折射与高光；
 * - API < 31 / 省电模式 / 列表内部：平滑回落至干净亮白磨砂或通透黑曜渐变，绝不发灰发脏。
 */
internal fun Modifier.kyantLiquidGlass(
    cornerRadius: Dp = 99.dp,
    isLight: Boolean = false,
    elevation: Dp = 11.dp,
    surfaceAlpha: Float? = null,
    pressGlowProvider: (() -> Float)? = null,
    pressGlow: Float = 0f,
    compactControl: Boolean = false,
): Modifier = composed {
    val spec = LiquidGlassSpec.of(isLight)
    val shape = rememberContinuousGlassShape(cornerRadius)
    val backdrop = LocalKyantBackdrop.current.takeIf { LocalMotion.current }

    if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        val veilColor = Ios27GlassOptics.surfaceVeilColor(isLight, surfaceAlpha)
        val highlightSpec = remember(isLight) { Ios27GlassOptics.highlight(isLight) }
        val shadowSpec = remember(isLight, elevation) { Ios27GlassOptics.shadow(isLight, elevation) }
        this.drawBackdrop(
            backdrop = backdrop,
            shape = { shape },
            effects = {
                vibrancy()
                blur(Ios27GlassOptics.blurDp(isLight).toPx())
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    val minDim = minOf(size.width, size.height)
                    val dimScale = (minDim / 54.dp.toPx()).coerceIn(0.45f, 1.05f)
                    lens(
                        refractionHeight = Ios27GlassOptics.refractionHeightDp(isLight).toPx() * dimScale,
                        refractionAmount = Ios27GlassOptics.refractionAmountDp(isLight).toPx() * dimScale,
                        depthEffect = false,
                        chromaticAberration = true,
                    )
                }
            },
            highlight = { highlightSpec },
            shadow = { shadowSpec },
            innerShadow = { null },
            onDrawSurface = {
                drawRect(veilColor)
                // 浅色顶部清透天光反射，强化 iOS 27 亮白立体玻璃感；深色仅给极轻柔过渡。
                drawRect(
                    brush = Brush.verticalGradient(
                        0f to Color.White.copy(alpha = if (isLight) 0.24f else 0.055f),
                        0.45f to Color.Transparent,
                        1f to if (isLight) Color.White.copy(alpha = 0.08f) else Color.Black.copy(alpha = 0.04f),
                    ),
                )
                val glow = (pressGlowProvider?.invoke() ?: pressGlow).coerceIn(0f, 1f)
                if (glow > 0.01f) {
                    drawRect(Color.White.copy(alpha = glow * if (isLight) 0.24f else 0.14f))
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
