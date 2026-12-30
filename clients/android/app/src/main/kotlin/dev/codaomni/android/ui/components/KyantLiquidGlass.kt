// 基于 Apache-2.0 开源引擎 kyant0/backdrop 与 kyant0/capsule 的 iOS 27 亮白液态玻璃统一封装。

package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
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
import com.kyant.backdrop.effects.colorControls
import com.kyant.backdrop.effects.effect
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
    // Backdrop 1.0.6 以 0.5 为对比度支点，灰阶输出为 0.62x + 0.40，不再叠加 vibrancy 的 1.5 倍饱和度。
    const val LightBlackLiftBrightness: Float = 0.21f
    const val LightBlackLiftContrast: Float = 0.62f
    const val LightBlackLiftSaturation: Float = 1.22f

    val DockBlurDp: Dp = 2.dp
    val DockRefractionHeightDp: Dp = 10.dp
    val DockRefractionAmountDp: Dp = 14.dp

    val MiniPlayerBlurDp: Dp = 2.dp
    val MiniPlayerRefractionHeightDp: Dp = 8.dp
    val MiniPlayerRefractionAmountDp: Dp = 12.dp

    fun blurDp(isLight: Boolean): Dp = if (isLight) 3.dp else 3.5.dp

    fun dockSurfaceColor(isLight: Boolean): Color = if (isLight) {
        Color(0xFFFAFAFA).copy(alpha = 0.22f)
    } else {
        Color(0xFF141418).copy(alpha = 0.34f)
    }

    fun miniPlayerSurfaceColor(isLight: Boolean): Color = if (isLight) {
        Color(0xFFFAFAFA).copy(alpha = 0.28f)
    } else {
        Color(0xFF18181E).copy(alpha = 0.40f)
    }

    fun surfaceVeilColor(isLight: Boolean, alphaOverride: Float? = null): Color = if (isLight) {
        Color(0xFFFAFAFA).copy(alpha = (alphaOverride ?: 0.22f).coerceIn(0.16f, 0.45f))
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

// 斜向跨过一行文字采样。只在邻域接近页面底色时淡化灰阶笔画，保留彩色封面的细节。
private const val SUPPRESS_INK_SHADER = """
uniform shader content;
uniform float3 paper;
uniform float2 bounds;
uniform float radius;
uniform float contrast;

float paperDistance(float2 p) {
    half4 c = content.eval(clamp(p, float2(0.5), bounds - 0.5));
    return length(c.rgb - paper * c.a) / contrast;
}

half4 main(float2 p) {
    half4 c = content.eval(p);
    float2 x = float2(0.45, 1.0) * radius;
    float2 y = float2(-0.45, 1.0) * radius;
    float d = 0.25 * (paperDistance(p - x) + paperDistance(p + x)
                    + paperDistance(p - y) + paperDistance(p + y));
    float chroma = max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
    float ink = (1.0 - smoothstep(0.55, 1.08, d)) * (1.0 - smoothstep(0.04, 0.14, chroma));
    return half4(mix(c.rgb, paper * c.a, ink * 0.93), c.a);
}
"""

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
    dockSurfaceColor: Color? = null,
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
        val veilColor = dockSurfaceColor ?: Ios27GlassOptics.surfaceVeilColor(isLight, surfaceAlpha)
        val effectiveBlur = blurDp ?: Ios27GlassOptics.blurDp(isLight)
        val effectiveRefractionHeight = refractionHeight ?: Ios27GlassOptics.DockRefractionHeightDp
        val effectiveRefractionAmount = refractionAmount ?: Ios27GlassOptics.DockRefractionAmountDp
        val highlightSpec = remember(isLight) { Ios27GlassOptics.highlight(isLight) }
        val shadowSpec = remember(isLight, elevation) { Ios27GlassOptics.shadow(isLight, elevation) }
        this.drawBackdrop(
            backdrop = backdrop,
            shape = { shape },
            effects = {
                if (isLight && dockSurfaceColor != null) {
                    colorControls(
                        brightness = Ios27GlassOptics.LightBlackLiftBrightness,
                        contrast = Ios27GlassOptics.LightBlackLiftContrast,
                        saturation = Ios27GlassOptics.LightBlackLiftSaturation,
                    )
                } else {
                    vibrancy()
                }
                if (dockSurfaceColor != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    val shader = obtainRuntimeShader("dockInk", SUPPRESS_INK_SHADER)
                    val paper = spec.pageCanvas
                    shader.setFloatUniform("paper", paper.red, paper.green, paper.blue)
                    shader.setFloatUniform("bounds", size.width, size.height)
                    shader.setFloatUniform("radius", 13.dp.toPx())
                    shader.setFloatUniform("contrast", if (isLight) Ios27GlassOptics.LightBlackLiftContrast else 1f)
                    effect(RenderEffect.createRuntimeShaderEffect(shader, "content"))
                }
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
