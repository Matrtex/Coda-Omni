// Android 实时背景取景与 Windows 1:1 液态玻璃 GPU 着色器引擎（严格复刻 LightLiquidGlassEffect.fx 与 DarkSpec 光学配方）。

package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.ui.unit.Dp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.roundToInt

/** 实时液态玻璃背景取景宿主：由主壳页面层录制，供悬浮胶囊与顶栏球实时取景折射（零自递归、零空闲重绘）。 */
@Stable
class LiquidGlassBackdropHost(val layer: GraphicsLayer) {
    var originInRoot by mutableStateOf(Offset.Zero)
    var sizePx by mutableStateOf(IntSize.Zero)
    var revision by mutableLongStateOf(0L)
        private set

    fun notifyChanged() {
        revision += 1L
    }
}

/** 仅向页面层之外的悬浮玻璃控件提供实时背景取景源（页面内部卡片保持 null 以防循环录制）。 */
val LocalLiquidGlassBackdrop = staticCompositionLocalOf<LiquidGlassBackdropHost?> { null }

/** 向页面内部滚动列表提供的轻通知句柄（仅触发悬浮玻璃重采样，不暴露取景绘制能力）。 */
val LocalBackdropScrollNotifier = staticCompositionLocalOf<(() -> Unit)?> { null }

/** 将 LazyColumn 滚动与布局变化实时同步至悬浮液态玻璃取景器（零重组、仅在滚动帧触发）。 */
@Composable
fun SyncLiquidGlassScroll(listState: LazyListState) {
    val notify = LocalBackdropScrollNotifier.current ?: return
    LaunchedEffect(listState, notify) {
        snapshotFlow {
            Triple(
                listState.firstVisibleItemIndex,
                listState.firstVisibleItemScrollOffset,
                listState.layoutInfo.totalItemsCount,
            )
        }.collect {
            notify()
        }
    }
}

/** 全屏通顶通底滚动区统一安全内边距：顶部避让标题栏与柔和雾幕，底部留足悬浮播放胶囊+底栏穿行高度（彻底消除底部白块）。 */
@Composable
fun rememberPageScrollPadding(extraTop: Dp = 68.dp, extraBottom: Dp = 166.dp): PaddingValues {
    val topInset = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val bottomInset = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    return PaddingValues(top = topInset + extraTop, bottom = bottomInset + extraBottom)
}

@Composable
fun rememberPageTopInset(extraTop: Dp = 68.dp): Dp =
    WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + extraTop

@Composable
fun rememberPageBottomInset(extraBottom: Dp = 166.dp): Dp =
    WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() + extraBottom

/** 将普通 ScrollState 滚动同步至悬浮液态玻璃取景器。 */
@Composable
fun SyncLiquidGlassScroll(scrollState: ScrollState) {
    val notify = LocalBackdropScrollNotifier.current ?: return
    LaunchedEffect(scrollState, notify) {
        snapshotFlow { scrollState.value to scrollState.maxValue }.collect {
            notify()
        }
    }
}

// 1:1 复刻 Windows LightLiquidGlassEffect.fx（Apple Music Web 纯净中性银白霜雾磨砂：零顶面白带、零彩虹色散、零黑边）
internal const val WINDOWS_LIGHT_LIQUID_GLASS_AGSL = """
    uniform shader uInput;
    uniform float2 uSize;
    uniform float uRadius;
    uniform float uInvBevel;
    uniform float uRefractPx;
    uniform float uSaturation;
    uniform float uVeilAlpha;
    uniform float uShadowLift;
    uniform float uEdgeDarken;
    uniform float uGrainOpacity;

    half4 main(float2 fragCoord) {
        float2 halfSize = uSize * 0.5;
        float2 p = fragCoord - halfSize;
        float r = min(uRadius, min(halfSize.x, halfSize.y));
        float2 innerHalf = max(halfSize - float2(r), float2(0.0));
        float2 q = abs(p) - innerHalf;
        float2 qPos = max(q, float2(0.0));
        float lenPos = length(qPos);
        float d = lenPos + min(max(q.x, q.y), 0.0) - r;

        float2 flatN = (q.x > q.y) ? float2(1.0, 0.0) : float2(0.0, 1.0);
        float isCorner = step(0.001, max(q.x, q.y));
        float2 n = mix(flatN, qPos / max(lenPos, 0.0001), isCorner) * sign(p);

        float edge = clamp(1.0 + d * uInvBevel, 0.0, 1.0);
        float edge2 = edge * edge;
        float edge4 = edge2 * edge2;
        float edge6 = edge4 * edge2;

        // 纯净直采高半径磨砂底色（极微边缘收敛，零重影与色散）
        float2 samplePos = clamp(
            fragCoord - n * (edge2 * uRefractPx),
            float2(0.0),
            max(uSize - float2(1.0), float2(0.0))
        );
        float3 rgb = uInput.eval(samplePos).rgb;

        // Windows 终版中性银白霜雾半透（通体一致、暗封面上呈现通透浅银灰）
        float luma = dot(rgb, float3(0.299, 0.587, 0.114));
        rgb = clamp(mix(float3(luma), rgb, uSaturation), 0.0, 1.0);
        float veil = clamp(uVeilAlpha + uShadowLift * (1.0 - luma), 0.0, 1.0);
        float3 frostTint = float3(0.945, 0.948, 0.955);
        rgb = mix(rgb, frostTint, veil);

        // 最外缘 1~1.5px 极克制轮廓厚度 + 细腻微颗粒（白底清晰独立，彻底零顶面白带）
        float rimDepth = edge6 * uEdgeDarken;
        float noise = fract(sin(dot(fragCoord, float2(12.9898, 78.233))) * 43758.5453) - 0.5;
        rgb = clamp(rgb - float3(rimDepth) + float3(noise * uGrainOpacity * 2.0), 0.0, 1.0);

        return half4(rgb, 1.0);
    }
"""

/** 1:1 执行与 Windows PC 终版完全统一的实时背景液态玻璃绘制（API 31+ 真磨砂，API 33+ 含浅色光学着色器）。 */
internal fun DrawScope.drawLiveWindowsLiquidGlass(
    backdrop: LiquidGlassBackdropHost,
    myOriginInRoot: Offset,
    cornerRadiusPx: Float,
    spec: LiquidGlassSpec,
    blurLayer: GraphicsLayer,
    lensLayer: GraphicsLayer,
    lightShader: RuntimeShader?,
): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return false
    val w = size.width.roundToInt()
    val h = size.height.roundToInt()
    if (w < 2 || h < 2 || backdrop.sizePx.width < 2 || backdrop.sizePx.height < 2) return false

    // 读取 revision 建立仅限绘制阶段（Draw Phase）的依赖订阅
    @Suppress("UNUSED_VARIABLE")
    val rev = backdrop.revision

    val relX = myOriginInRoot.x - backdrop.originInRoot.x
    val relY = myOriginInRoot.y - backdrop.originInRoot.y

    // 对齐 Windows WPF BlurEffect（浅色 28dp / 深色 34dp 等效柔和磨砂半径）并外扩 bleed 杜绝边缘暗边
    val blurRadiusPx = (if (spec.isLight) 20.dp else 26.dp).toPx()
    val bleedPx = ceil(blurRadiusPx * 1.4f).toInt().coerceAtLeast(16)
    val blurW = w + bleedPx * 2
    val blurH = h + bleedPx * 2

    blurLayer.renderEffect = RenderEffect.createBlurEffect(
        blurRadiusPx,
        blurRadiusPx,
        Shader.TileMode.CLAMP,
    ).asComposeRenderEffect()
    blurLayer.record(size = IntSize(blurW, blurH)) {
        drawRect(color = spec.pageCanvas)
        translate(left = bleedPx - relX, top = bleedPx - relY) {
            drawLayer(backdrop.layer)
        }
    }

    if (spec.isLight) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && lightShader != null) {
            val minDimDp = minOf(size.width, size.height) / density
            val dimScale = (minDimDp / 52f).coerceIn(0.38f, 1f)
            val bevelPx = (5.0f * dimScale).dp.toPx().coerceAtLeast(1f)
            val refractPx = (1.6f * dimScale).dp.toPx()

            lightShader.setFloatUniform("uSize", size.width, size.height)
            lightShader.setFloatUniform("uRadius", cornerRadiusPx)
            lightShader.setFloatUniform("uInvBevel", 1f / bevelPx)
            lightShader.setFloatUniform("uRefractPx", refractPx)
            lightShader.setFloatUniform("uSaturation", 1.14f)
            lightShader.setFloatUniform("uVeilAlpha", 0.50f)
            lightShader.setFloatUniform("uShadowLift", 0.17f)
            lightShader.setFloatUniform("uEdgeDarken", 0.036f)
            lightShader.setFloatUniform("uGrainOpacity", 0.008f)

            lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                lightShader,
                "uInput",
            ).asComposeRenderEffect()
            lensLayer.record(size = IntSize(w, h)) {
                translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                    drawLayer(blurLayer)
                }
            }
            drawLayer(lensLayer)
        } else {
            translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                drawLayer(blurLayer)
            }
            drawRoundRect(
                color = Color(0x88F1F2F4),
                cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
            )
            drawRoundRect(
                color = Color(0x0E000000),
                cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
                style = Stroke(width = 0.75.dp.toPx()),
            )
        }
        return true
    }

    // 深色模式：1:1 对齐 Windows DarkSpec（高半径实景磨砂 + #720B0B0E 烟熏黑曜石 + 极隐高光 + 0.6dp 暗晶细边）
    translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
        drawLayer(blurLayer)
    }
    drawRoundRect(
        color = Color(0x720B0B0E),
        cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
    )
    drawRoundRect(
        brush = Brush.verticalGradient(
            0.0f to spec.sheenTop,
            0.45f to spec.sheenMid,
            1.0f to spec.sheenBottom,
        ),
        cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
    )
    if (spec.borderWidth > 0.dp) {
        drawRoundRect(
            brush = Brush.verticalGradient(
                0.0f to spec.borderTop,
                0.50f to spec.borderMid,
                1.0f to spec.borderBottom,
            ),
            cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
            style = Stroke(width = spec.borderWidth.toPx()),
        )
    }
    return true
}
