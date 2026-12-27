// Android 实时背景取景与 OriginOS 7 / iOS 26 物理光学液态玻璃 AGSL 着色引擎（深浅双模式真折射、动态透彩与方向性边缘光）。

package dev.codaomni.android.ui.components

import dev.codaomni.android.LocalPane
import androidx.compose.foundation.layout.safeDrawing
import dev.codaomni.android.hidePageHeader
import androidx.compose.ui.platform.LocalDensity
import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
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
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.roundToInt

/** 深浅双模式与播放胶囊同步的统一液态玻璃光学参数基准。 */
internal object LiquidGlassOpticalParams {
    fun blurRadiusDp(isLight: Boolean): Dp = if (isLight) 7.5.dp else 12.dp
    fun tintAlpha(isLight: Boolean, requested: Float = 0.52f): Float =
        if (isLight) (0.44f + requested * 0.28f).coerceIn(0.58f, 0.78f) else 0.25f
    const val saturation: Float = 1.35f
    val bevelDp: Dp = 7.5.dp
    fun refractDp(isLight: Boolean): Dp = if (isLight) 8.dp else 6.5.dp
    val dispersionDp: Dp = 0.75.dp
}

/** 实时液态玻璃背景取景宿主：由主壳页面层或播放页背景层录制，供悬浮胶囊与控制球实时取景折射（零自递归、零空闲重绘）。 */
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

// 歌手页头图滚出后仍隐藏主标题，只切换状态栏的图标和底色。
internal enum class ArtistHeader { Hidden, Portrait, List }
internal val LocalImmersiveHeroSetter = staticCompositionLocalOf<((ArtistHeader) -> Unit)?> { null }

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

// 底栏实测高度已包含播放器和系统安全区。键盘弹出时由页面的 imePadding 接管。
internal val LocalPageDockHeight = compositionLocalOf { 0.dp }

@Composable
fun rememberPageScrollPadding(extraTop: Dp = 68.dp, extraBottom: Dp = 12.dp): PaddingValues =
    PaddingValues(top = rememberPageTopInset(extraTop), bottom = rememberPageBottomInset(extraBottom))

@Composable
fun rememberPageTopInset(extraTop: Dp = 68.dp): Dp {
    val density = LocalDensity.current
    val top = (WindowInsets.safeDrawing.getTop(density) - LocalPane.current.margins.getTop(density)).coerceAtLeast(0)
    return with(density) { top.toDp() } + if (hidePageHeader()) 4.dp else extraTop
}

@Composable
fun rememberPageBottomInset(extraBottom: Dp = 12.dp): Dp {
    val dock = LocalPageDockHeight.current
    // 有底栏时内容直接延伸到导航栏上沿，让播放胶囊上半部能取景到模糊内容；无底栏时保留呼吸感。
    return if (dock > 0.dp) dock else extraBottom
}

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

// 抽屉和胶囊共用同一套亮度补偿与边缘阴影。
internal const val LIGHT_GLASS_AGSL = """
    float3 lightGlass(float3 rgb, float luma, float tint, float edgeDp) {
        // 深色封面上增加遮光，亮部保留透色。只在窄边缘压暗以衬托高光。
        float veil = clamp(tint + 0.18 * (1.0 - luma), 0.58, 0.84);
        float shade = (1.0 - smoothstep(0.0, 1.5, edgeDp)) * 0.065;
        return mix(rgb, float3(0.960, 0.968, 0.980), veil) - float3(shade);
    }
"""

internal const val ORIGIN_LIQUID_GLASS_AGSL = """
    $LIGHT_GLASS_AGSL
    uniform shader uInput;
    uniform float2 uSize;
    uniform float uRadius;
    uniform float uPxPerDp;
    uniform float uBevelPx;
    uniform float uRefractPx;
    uniform float uDispersionPx;
    uniform float uIsLight;
    uniform float uTintAlpha;
    uniform float uSaturation;
    uniform float uPressGlow;
    uniform float uEndFadePx;

    float pillSdf(float2 p, float2 innerHalf, float r) {
        float2 q = abs(p) - innerHalf;
        return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - r;
    }

    half4 main(float2 fragCoord) {
        float2 halfSize = uSize * 0.5;
        float2 p = fragCoord - halfSize;
        float r = min(uRadius, min(halfSize.x, halfSize.y));
        float2 innerHalf = max(halfSize - float2(r), float2(0.0));
        float d = pillSdf(p, innerHalf, r);

        // 连续有限差分求 C1 光滑法线，彻底消除直线段与圆弧交界折痕
        float eps = 1.0;
        float gx = pillSdf(p + float2(eps, 0.0), innerHalf, r) - pillSdf(p - float2(eps, 0.0), innerHalf, r);
        float gy = pillSdf(p + float2(0.0, eps), innerHalf, r) - pillSdf(p - float2(0.0, eps), innerHalf, r);
        float2 g = float2(gx, gy);
        float gLen = length(g);
        float2 n = (gLen > 0.0001) ? (g / gLen) : float2(0.0, -1.0);

        // 紧凑玻璃边缘倒角（仅外缘 7~8dp 弯折光线，内区平滑无畸变）
        float edgeDistPx = max(-d, 0.0);
        float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
        float bevelSlope = pow(1.0 - inset, 2.8);

        float2 basePos = fragCoord - n * (bevelSlope * uRefractPx) - p * (0.018 * inset);
        float2 disp = n * (bevelSlope * uDispersionPx);
        float2 maxC = max(uSize - float2(1.0), float2(0.0));

        float rCh = uInput.eval(clamp(basePos - disp, float2(0.0), maxC)).r;
        float gCh = uInput.eval(clamp(basePos,        float2(0.0), maxC)).g;
        float bCh = uInput.eval(clamp(basePos + disp, float2(0.0), maxC)).b;
        float3 rgb = float3(rCh, gCh, bCh);

        // OriginOS 7 动态透彩：彩色区域增艳通透，暗部抑制噪点
        float luma = dot(rgb, float3(0.299, 0.587, 0.114));
        float satBoost = mix(1.0, uSaturation, smoothstep(0.05, 0.28, luma));
        rgb = clamp(mix(float3(luma), rgb, satBoost), 0.0, 1.0);

        if (uIsLight > 0.5) {
            rgb = lightGlass(rgb, luma, uTintAlpha, edgeDistPx / uPxPerDp);
        } else {
            // 深色液态水晶：与浅色模式和播放胶囊共享统一光学参数基准
            float adaptiveShade = clamp(0.55 + uTintAlpha + 0.08 * smoothstep(0.32, 0.88, luma), 0.78, 0.90);
            float3 obsidianTint = float3(0.050, 0.055, 0.070);
            rgb = mix(rgb, obsidianTint, adaptiveShade);
            rgb += float3(0.018, 0.022, 0.030) * (1.0 - bevelSlope * 0.5);
        }

        // 统一柔和边缘光（深浅双模式与播放胶囊同步，无孤立亮斑）
        float crispRim = smoothstep(1.35 * uPxPerDp, 0.45 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.35 * uPxPerDp, edgeDistPx);
        float2 lightDir = normalize(float2(-0.74, -0.67));
        float specularMask = 0.16 + pow(max(dot(n, lightDir), 0.0), 3.4) * 0.52 + pow(max(dot(n, -lightDir), 0.0), 4.0) * 0.22;
        float3 envLight = mix(float3(0.92, 0.95, 1.0), clamp(rgb * 1.30 + 0.18, 0.0, 1.0), 0.45);
        float rimPower = (uIsLight > 0.5 ? 0.36 : 0.22);
        rgb += envLight * (crispRim * specularMask * rimPower);

        // OriginOS 7 点触弥散光反馈
        if (uPressGlow > 0.005) {
            float radial = 1.0 - clamp(length(p / max(halfSize, float2(1.0))), 0.0, 1.0);
            float glow = radial * radial * uPressGlow * ((uIsLight > 0.5) ? 0.18 : 0.14);
            rgb += float3(glow);
        }

        // 细腻光学防带噪点
        float noise = fract(sin(dot(fragCoord, float2(12.9898, 78.233))) * 43758.5453) - 0.5;
        rgb = clamp(rgb + float3(noise * 0.010), 0.0, 1.0);

        // 预乘透明度让磨砂、折射和高光一起过渡到下层，不在边界残留白线。
        float opacity = 1.0;
        if (uEndFadePx != 0.0) {
            float edge = uEndFadePx > 0.0 ? uSize.x - fragCoord.x : fragCoord.x;
            opacity = smoothstep(0.0, abs(uEndFadePx), edge);
        }
        return half4(rgb * opacity, opacity);
    }
"""

/** 统一实时背景 OriginOS 7 光学液态玻璃绘制（API 31+ 空间体系模糊，API 33+ 深浅双模式全物理凸面折射着色器）。 */
internal fun DrawScope.drawLiveOriginLiquidGlass(
    backdrop: LiquidGlassBackdropHost,
    myOriginInRoot: Offset,
    cornerRadiusPx: Float,
    blurRadiusPx: Float,
    endFadePx: Float,
    spec: LiquidGlassSpec,
    tintAlpha: Float,
    pressGlow: Float,
    blurLayer: GraphicsLayer,
    lensLayer: GraphicsLayer,
    glassShader: RuntimeShader?,
    blurCacheKey: MutableState<String>? = null,
): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return false
    val w = size.width.roundToInt()
    val h = size.height.roundToInt()
    if (w < 2 || h < 2 || backdrop.sizePx.width < 2 || backdrop.sizePx.height < 2) return false

    val rev = backdrop.revision

    val relX = myOriginInRoot.x - backdrop.originInRoot.x
    val relY = myOriginInRoot.y - backdrop.originInRoot.y

    // 统一液态玻璃空间模糊（与播放胶囊同步，仅在底层页面滚动或几何变动时重录）
    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(16)
    val blurW = w + bleedPx * 2
    val blurH = h + bleedPx * 2

    val nextBlurKey = "$rev:${backdrop.sizePx.width}x${backdrop.sizePx.height}:${w}x${h}:${relX.roundToInt()},${relY.roundToInt()}:${spec.isLight}:$blurRadiusPx"
    if (blurCacheKey == null || blurCacheKey.value != nextBlurKey) {
        blurCacheKey?.value = nextBlurKey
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
    }

    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && glassShader != null) {
        val minDimDp = minOf(size.width, size.height) / density
        val dimScale = (minDimDp / 52f).coerceIn(0.45f, 1.12f)
        val bevelPx = (LiquidGlassOpticalParams.bevelDp.value * dimScale).dp.toPx().coerceAtLeast(6f)
        val refractPx = (LiquidGlassOpticalParams.refractDp(spec.isLight).value * dimScale).dp.toPx()
        val dispersionPx = (LiquidGlassOpticalParams.dispersionDp.value * dimScale).dp.toPx()

        glassShader.setFloatUniform("uSize", size.width, size.height)
        glassShader.setFloatUniform("uRadius", cornerRadiusPx)
        glassShader.setFloatUniform("uEndFadePx", endFadePx)
        glassShader.setFloatUniform("uPxPerDp", density)
        glassShader.setFloatUniform("uBevelPx", bevelPx)
        glassShader.setFloatUniform("uRefractPx", refractPx)
        glassShader.setFloatUniform("uDispersionPx", dispersionPx)
        glassShader.setFloatUniform("uIsLight", if (spec.isLight) 1f else 0f)
        glassShader.setFloatUniform("uTintAlpha", LiquidGlassOpticalParams.tintAlpha(spec.isLight, tintAlpha))
        glassShader.setFloatUniform("uSaturation", LiquidGlassOpticalParams.saturation)
        glassShader.setFloatUniform("uPressGlow", pressGlow.coerceIn(0f, 1f))

        lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
            glassShader,
            "uInput",
        ).asComposeRenderEffect()
        lensLayer.record(size = IntSize(w, h)) {
            translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                drawLayer(blurLayer)
            }
        }
        drawLayer(lensLayer)
        return true
    }

    // API 31–32 回退：轻透空间模糊 + 动态透彩半透，彻底零死白边
    translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
        drawLayer(blurLayer)
    }
    drawRoundRect(
        color = if (spec.isLight) Color(0xC2F6F8FC) else Color(0xD80E1016),
        cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
    )
    drawRoundRect(
        brush = Brush.verticalGradient(
            0.0f to Color.White.copy(alpha = if (spec.isLight) 0.16f else 0.06f),
            0.42f to Color.Transparent,
            1.0f to Color.Black.copy(alpha = if (spec.isLight) 0.03f else 0.08f),
        ),
        cornerRadius = CornerRadius(cornerRadiusPx, cornerRadiusPx),
    )
    return true
}
