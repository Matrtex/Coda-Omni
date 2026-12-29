// Android 双主题液态玻璃材质、实时折射与独立控制球。

package dev.codaomni.android.ui.components

import android.graphics.RuntimeShader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp

/** 全应用唯一液态玻璃深浅双套光学参数基准（1:1 对齐 Windows LiquidGlassMaterial.cs）。 */
@Immutable
data class LiquidGlassSpec(
    val isLight: Boolean,
    val pageCanvas: Color,
    val fallbackFillTop: Color,
    val fallbackFillBottom: Color,
    val sheenTop: Color,
    val sheenMid: Color,
    val sheenBottom: Color,
    val borderTop: Color,
    val borderMid: Color,
    val borderBottom: Color,
    val borderWidth: Dp,
    val shadowColor: Color,
    val foregroundInk: Color,
    val secondaryInk: Color,
    val mutedInk: Color,
    val activeAccent: Color,
    val activePillBg: Color,
    val activePillBorder: Color,
    val surfaceCardBg: Color,
    val surfaceBorder: Color,
    val dividerColor: Color,
    val primaryCtaBg: Color,
    val primaryCtaFg: Color,
    val secondaryCtaBg: Color,
    val secondaryCtaFg: Color,
    val inputBg: Color,
    val inputBorder: Color,
    val inputFocusBorder: Color,
    val trackBg: Color,
    val trackFill: Color,
) {
    internal val pageTile by lazy { createPageTile() }

    companion object {
        /** 深色模式唯一参数：黑曜石画布 #0B0B0D、通透液态黑曜水晶、360° 零生硬白边。 */
        val Dark = LiquidGlassSpec(
            isLight = false,
            pageCanvas = Color(0xFF0B0B0D),
            fallbackFillTop = Color(0xCC191B22),
            fallbackFillBottom = Color(0xC4111319),
            sheenTop = Color(0x0BFFFFFF),
            sheenMid = Color.Transparent,
            sheenBottom = Color(0x0A000000),
            borderTop = Color.Transparent,
            borderMid = Color.Transparent,
            borderBottom = Color.Transparent,
            borderWidth = 0.dp,
            shadowColor = Color.Black.copy(alpha = 0.46f),
            foregroundInk = Color(0xFFF5F7FA),
            secondaryInk = Color(0xFFE5E7EB),
            mutedInk = Color(0xFFCDD0D8),
            activeAccent = Color(0xFFF5F7FA),
            activePillBg = Color(0x1EFFFFFF),
            activePillBorder = Color.Transparent,
            surfaceCardBg = Color(0x12FFFFFF),
            surfaceBorder = Color(0x0BFFFFFF),
            dividerColor = Color(0x12FFFFFF),
            primaryCtaBg = Color(0xFFF2F3F6),
            primaryCtaFg = Color(0xFF0E0F12),
            secondaryCtaBg = Color(0x18FFFFFF),
            secondaryCtaFg = Color(0xFFF2F3F6),
            inputBg = Color(0x12FFFFFF),
            inputBorder = Color(0x12FFFFFF),
            inputFocusBorder = Color(0x32FFFFFF),
            trackBg = Color(0x2EFFFFFF),
            trackFill = Color(0xFFF2F3F6),
        )

        /** 浅色模式唯一参数（1:1 同步 Windows LightSpec：瓷白画布 #FAFAFB、中性银白霜雾 #F5F6F9/#ECEDF2、零顶面白带与零黑边）。 */
        val Light = LiquidGlassSpec(
            isLight = true,
            pageCanvas = Color(0xFFFAFAFB),
            fallbackFillTop = Color(0xF5F5F6F9),
            fallbackFillBottom = Color(0xF0ECEDF2),
            sheenTop = Color.Transparent,
            sheenMid = Color.Transparent,
            sheenBottom = Color.Transparent,
            borderTop = Color.Transparent,
            borderMid = Color.Transparent,
            borderBottom = Color.Transparent,
            borderWidth = 0.dp,
            shadowColor = Color.Black.copy(alpha = 0.17f),
            foregroundInk = Color(0xE8141518),
            secondaryInk = Color(0xFF30323A),
            mutedInk = Color(0xFF454852),
            activeAccent = Color(0xFF141518),
            activePillBg = Color(0x14141518),
            activePillBorder = Color.Transparent,
            surfaceCardBg = Color(0xFFF2F3F6),
            surfaceBorder = Color.Transparent,
            dividerColor = Color(0x12141518),
            primaryCtaBg = Color(0xFF141518),
            primaryCtaFg = Color(0xFFFFFFFF),
            secondaryCtaBg = Color(0x10141518),
            secondaryCtaFg = Color(0xFF141518),
            inputBg = Color(0xFFEFF0F4),
            inputBorder = Color.Transparent,
            inputFocusBorder = Color(0x24141518),
            trackBg = Color(0x22141518),
            trackFill = Color(0xFF141518),
        )

        fun of(isLight: Boolean): LiquidGlassSpec = if (isLight) Light else Dark
    }
}

// 弹窗、输入框和菜单与主页面同步，避免深色模式下弹出默认浅色面板。
@Composable
internal fun CodaTheme(isLight: Boolean, content: @Composable () -> Unit) {
    val spec = LiquidGlassSpec.of(isLight)
    val colors = remember(spec) {
        val scheme = if (isLight) lightColorScheme() else darkColorScheme()
        scheme.copy(
            primary = spec.primaryCtaBg, onPrimary = spec.primaryCtaFg,
            surface = spec.pageCanvas, onSurface = spec.foregroundInk,
            surfaceContainerHigh = if (isLight) spec.surfaceCardBg else Color(0xFF202126),
            onSurfaceVariant = spec.secondaryInk, outline = spec.mutedInk,
        )
    }
    MaterialTheme(colorScheme = colors) {
        Surface(modifier = Modifier.fillMaxSize(), color = spec.pageCanvas, content = content)
    }
}

/** 统一液态玻璃修饰符：存在实时取景宿主时执行 OriginOS 7 / iOS 26 深浅双模式全物理凸面折射着色器；独立卡片平滑回落。 */
fun Modifier.iosLiquidGlass(
    cornerRadius: Dp = 99.dp,
    tintAlpha: Float = 0.46f,
    elevation: Dp = 10.dp,
    isLight: Boolean = false,
    pressGlow: Float = 0f,
    blurRadius: Dp = LiquidGlassOpticalParams.blurRadiusDp(isLight),
    endFadeWidth: Dp = 0.dp,
    compactControl: Boolean = false,
    pressGlowProvider: (() -> Float)? = null,
): Modifier = composed {
    val spec = LiquidGlassSpec.of(isLight)
    val shape = remember(cornerRadius) { IosSquircleShape(cornerRadius) }
    val backdrop = LocalLiquidGlassBackdrop.current.takeIf { LocalMotion.current }
    var myOriginInRoot by remember { mutableStateOf(Offset.Unspecified) }

    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        rememberGraphicsLayer()
    } else {
        null
    }
    // 恢复前台或重新开启动效时，新的模糊层尚未录制，不能复用旧层的缓存键。
    val cache = remember(backdrop, blurLayer) { GlassLayerCache() }
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        rememberGraphicsLayer()
    } else {
        null
    }
    val glassShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(ORIGIN_LIQUID_GLASS_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    // 无实时着色器时隔离磨砂背景，避免透明蒙版擦除下方页面。正常路径直接在着色器中收边。
    val maskFallback = endFadeWidth > 0.dp && glassShader == null
    this
        .then(
            if (backdrop != null) {
                Modifier.onGloballyPositioned { coords ->
                    myOriginInRoot = coords.positionInRoot()
                }
            } else {
                Modifier
            },
        )
        .shadow(
            elevation = elevation,
            shape = shape,
            clip = false,
            ambientColor = spec.shadowColor,
            spotColor = spec.shadowColor,
        )
        .then(
            if (maskFallback) Modifier.graphicsLayer {
                this.shape = shape
                clip = true
                compositingStrategy = CompositingStrategy.Offscreen
            } else Modifier.clip(shape),
        )
        .drawBehind {
            val fade = endFadeWidth.toPx().coerceIn(0f, size.width)
            val rtl = layoutDirection == LayoutDirection.Rtl
            val radiusPx = minOf(cornerRadius.toPx(), minOf(size.width, size.height) / 2f)
            val resolvedGlow = pressGlowProvider?.invoke() ?: pressGlow
            val renderedLive = backdrop != null &&
                blurLayer != null &&
                myOriginInRoot != Offset.Unspecified &&
                drawLiveOriginLiquidGlass(
                    backdrop = backdrop,
                    myOriginInRoot = myOriginInRoot,
                    cornerRadiusPx = radiusPx,
                    blurRadiusPx = blurRadius.toPx(),
                    endFadePx = if (rtl) -fade else fade,
                    spec = spec,
                    tintAlpha = tintAlpha,
                    pressGlow = resolvedGlow,
                    blurLayer = blurLayer,
                    lensLayer = lensLayer ?: blurLayer,
                    glassShader = glassShader,
                    cache = cache,
                )

            if (compactControl) {
                drawControlGlass(spec, renderedLive, tintAlpha, resolvedGlow)
            } else if (!renderedLive) {
                if (spec.isLight) {
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(spec.fallbackFillTop, spec.fallbackFillBottom),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                } else {
                    val alphaScale = 0.96f
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                spec.fallbackFillTop.copy(alpha = alphaScale),
                                spec.fallbackFillBottom.copy(alpha = alphaScale),
                            ),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            0.0f to spec.sheenTop,
                            0.45f to spec.sheenMid,
                            1.0f to spec.sheenBottom,
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
                if (resolvedGlow > 0.01f) {
                    drawRoundRect(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                Color.White.copy(alpha = resolvedGlow * (if (spec.isLight) 0.24f else 0.16f)),
                                Color.Transparent,
                            ),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
            }
            if (maskFallback && fade > 0f) {
                val edge = if (rtl) 0f else size.width
                drawRect(
                    brush = Brush.horizontalGradient(
                        0f to Color.Black, 0.25f to Color.Black.copy(alpha = 0.844f),
                        0.5f to Color.Black.copy(alpha = 0.5f), 0.75f to Color.Black.copy(alpha = 0.156f),
                        1f to Color.Transparent,
                        startX = if (rtl) fade else edge - fade, endX = edge,
                    ),
                    blendMode = BlendMode.DstIn,
                )
            }
        }
}

/** 带轻微缩放与 OriginOS 7 点触弥散光反馈的圆形悬浮液态玻璃控制球。 */
@Composable
fun LiquidGlassOrbButton(
    size: Dp,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    isLight: Boolean = false,
    enabled: Boolean = true,
    touchSize: Dp = size,
    content: @Composable BoxScope.() -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scaleState = animateFloatAsState(
        targetValue = if (pressed) 0.95f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.001f,
        label = "orbScale",
    )
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "orbTouchGlow",
    )

    Box(
        modifier = modifier
            .clickable(
                interactionSource = interaction, indication = null, enabled = enabled,
                role = androidx.compose.ui.semantics.Role.Button, onClick = onClick,
            )
            .padding((touchSize - size).coerceAtLeast(0.dp) / 2)
            .size(size)
            .graphicsLayer {
                val s = scaleState.value
                scaleX = s
                scaleY = s
            }
            .compactGlass(isLight) { pressGlowState.value },
        contentAlignment = Alignment.Center,
        content = content,
    )
}
