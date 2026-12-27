// 固定胶囊形液态玻璃容器：复用播放胶囊同款 AGSL 折射/模糊与降级渐变。
package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.roundToInt

@Composable
internal fun CapsuleLiquidGlassBox(
    isLight: Boolean,
    modifier: Modifier = Modifier,
    cornerRadius: Dp? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val density = LocalDensity.current
    val backdrop = LocalLiquidGlassBackdrop.current.takeIf { LocalMotion.current }
    var originInRoot by remember { mutableStateOf(Offset.Unspecified) }

    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    val blurKeyState = remember(blurLayer) { mutableStateOf("") }
    val shader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(MINI_PLAYER_CAPSULE_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .onGloballyPositioned { coords -> originInRoot = coords.positionInRoot() }
            .drawBehind {
                val w = size.width
                val h = size.height
                if (w < 2f || h < 2f) return@drawBehind

                val pillHalfW = w * 0.5f
                val pillHalfH = h * 0.5f
                val pillCx = w * 0.5f
                val cy = h * 0.5f
                val radiusPx = cornerRadius?.toPx()?.coerceAtMost(pillHalfH) ?: pillHalfH

                if (
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    backdrop != null &&
                    blurLayer != null &&
                    lensLayer != null &&
                    shader != null &&
                    originInRoot != Offset.Unspecified &&
                    backdrop.sizePx.width >= 2
                ) {
                    val rev = backdrop.revision
                    val relX = originInRoot.x - backdrop.originInRoot.x
                    val relY = originInRoot.y - backdrop.originInRoot.y
                    val blurRadiusPx = LiquidGlassOpticalParams.blurRadiusDp(isLight).toPx()
                    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(16)

                    val blurKey = "$rev:${backdrop.sizePx.width}x${backdrop.sizePx.height}:${w.roundToInt()}x${h.roundToInt()}:${relX.roundToInt()},${relY.roundToInt()}:$isLight"
                    if (blurKeyState.value != blurKey) {
                        blurKeyState.value = blurKey
                        blurLayer.renderEffect = RenderEffect.createBlurEffect(
                            blurRadiusPx,
                            blurRadiusPx,
                            Shader.TileMode.CLAMP,
                        ).asComposeRenderEffect()
                        blurLayer.record(size = IntSize(w.roundToInt() + bleedPx * 2, h.roundToInt() + bleedPx * 2)) {
                            drawRect(color = spec.pageCanvas)
                            translate(left = bleedPx - relX, top = bleedPx - relY) {
                                drawLayer(backdrop.layer)
                            }
                        }
                    }

                    shader.setFloatUniform("uDockCanvas", 0f, 0f, 0f, 0f)
                    shader.setFloatUniform("uSize", w, h)
                    shader.setFloatUniform("uPillCenter", pillCx, cy)
                    shader.setFloatUniform("uPillHalf", pillHalfW, pillHalfH)
                    shader.setFloatUniform("uPillR", radiusPx)
                    shader.setFloatUniform("uExpand", 1f)
                    shader.setFloatUniform("uTension", 0f)
                    shader.setFloatUniform("uFlowDir", 1f)
                    shader.setFloatUniform("uIsLight", if (isLight) 1f else 0f)
                    shader.setFloatUniform("uTintAlpha", LiquidGlassOpticalParams.tintAlpha(isLight))
                    shader.setFloatUniform("uSaturation", LiquidGlassOpticalParams.saturation)
                    shader.setFloatUniform("uPxPerDp", this.density)
                    shader.setFloatUniform("uBevelPx", LiquidGlassOpticalParams.bevelDp.toPx())
                    shader.setFloatUniform("uRefractPx", LiquidGlassOpticalParams.refractDp(isLight).toPx())
                    shader.setFloatUniform("uDispersionPx", LiquidGlassOpticalParams.dispersionDp.toPx())
                    shader.setFloatUniform("uPressGlow", 0f)

                    lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                        shader,
                        "uInput",
                    ).asComposeRenderEffect()
                    lensLayer.record(size = IntSize(w.roundToInt(), h.roundToInt())) {
                        translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                            drawLayer(blurLayer)
                        }
                    }
                    drawLayer(lensLayer)
                } else {
                    val fillBrush = Brush.verticalGradient(listOf(spec.fallbackFillTop, spec.fallbackFillBottom))
                    drawRoundRect(
                        brush = fillBrush,
                        topLeft = Offset(pillCx - pillHalfW, cy - pillHalfH),
                        size = Size(pillHalfW * 2f, pillHalfH * 2f),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
            },
        contentAlignment = Alignment.Center,
        content = content,
    )
}
