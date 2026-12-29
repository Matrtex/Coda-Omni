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

/** iOS 27 标志性点缀红（用于导航激活态、搜索图标与喜欢红心）。 */
internal val IOS27_ACCENT_RED = Color(0xFFFA2D48)

/** 深浅双模式与播放胶囊同步的统一液态玻璃光学参数基准（全局唯一材质真源，定稿方案 A 清透折射体系）。 */
internal object LiquidGlassOpticalParams {
    fun blurRadiusDp(isLight: Boolean): Dp = if (isLight) 7.5.dp else 12.dp
    fun unifiedBlurRadiusDp(isLight: Boolean): Dp = blurRadiusDp(isLight)
    fun unifiedRequestedTint(isLight: Boolean): Float = if (isLight) 0.42f else 0.24f
    fun tintAlpha(isLight: Boolean, requested: Float = 0.52f): Float =
        if (isLight) (0.44f + requested * 0.28f).coerceIn(0.58f, 0.78f)
        else (0.14f + requested * 0.48f).coerceIn(0.20f, 0.62f)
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

/** 向主壳底栏上报当前页纵向滚动事件（dp 归一化距离、真实位移、滚动活跃态与触底标记）。 */
internal val LocalDockScrollReporter = staticCompositionLocalOf<((DockScrollEvent) -> Unit)?> { null }

// 歌手页头图与主色背景滚动状态，用于自动反色切换系统状态栏图标明暗。
internal enum class ArtistHeader { Hidden, PortraitDark, PortraitLight, CanvasDark, CanvasLight }
internal val LocalImmersiveHeroSetter = staticCompositionLocalOf<((ArtistHeader) -> Unit)?> { null }

/** 将 LazyColumn 滚动与布局变化实时同步至悬浮液态玻璃取景器，并按真实像素位移驱动底栏融合状态（无跨项跳变伪脉冲）。 */
@Composable
fun SyncLiquidGlassScroll(listState: LazyListState) {
    val notify = LocalBackdropScrollNotifier.current
    val reportDockScroll = LocalDockScrollReporter.current
    val density = LocalDensity.current.density.coerceAtLeast(1f)
    if (notify == null && reportDockScroll == null) return
    LaunchedEffect(listState, notify, reportDockScroll, density) {
        val knownTopSizes = HashMap<Int, Int>(4)
        var prevIndex = listState.firstVisibleItemIndex
        var prevVisibleOffsets = listState.layoutInfo.visibleItemsInfo.associate { it.index to it.offset }
        snapshotFlow {
            val info = listState.layoutInfo
            val offsets = HashMap<Int, Int>(info.visibleItemsInfo.size)
            for (item in info.visibleItemsInfo) {
                offsets[item.index] = item.offset
                if (item.index < 4 && item.size > 0) {
                    knownTopSizes[item.index] = item.size
                }
            }
            Triple(
                listState.firstVisibleItemIndex to listState.firstVisibleItemScrollOffset,
                listState.isScrollInProgress to !listState.canScrollForward,
                offsets,
            )
        }.collect { (pos, flags, curOffsets) ->
            notify?.invoke()
            if (reportDockScroll != null) {
                val (idx, off) = pos
                val (isScrolling, atBottomEdge) = flags
                // 使用前后帧共同可见项的真实 offset 差值计算滚动增量，彻底消除跨 item 边界产生的假 ±120px 脉冲。
                var deltaPx = 0f
                var matched = false
                for ((itemIndex, curOff) in curOffsets) {
                    val prevOff = prevVisibleOffsets[itemIndex]
                    if (prevOff != null) {
                        deltaPx = (prevOff - curOff).toFloat()
                        matched = true
                        break
                    }
                }
                if (!matched && isScrolling && prevVisibleOffsets.isNotEmpty() && curOffsets.isNotEmpty()) {
                    deltaPx = when {
                        idx > prevIndex -> 72f * density
                        idx < prevIndex -> -72f * density
                        else -> 0f
                    }
                }
                prevIndex = idx
                prevVisibleOffsets = curOffsets

                val distanceFromTopPx = if (idx < 4) {
                    var sum = off.toFloat()
                    for (i in 0 until idx) {
                        sum += (knownTopSizes[i] ?: 0).toFloat()
                    }
                    sum
                } else {
                    Float.MAX_VALUE
                }
                val distanceFromTopDp = if (distanceFromTopPx == Float.MAX_VALUE) {
                    Float.MAX_VALUE
                } else {
                    distanceFromTopPx / density
                }
                reportDockScroll(
                    DockScrollEvent(
                        distanceFromTopDp = distanceFromTopDp,
                        deltaDp = deltaPx / density,
                        isScrolling = isScrolling,
                        atBottomEdge = atBottomEdge,
                    ),
                )
            }
        }
    }
}

// 底栏实测高度已包含播放器和系统安全区。键盘弹出时由页面的 imePadding 接管。
internal val LocalPageDockHeight = compositionLocalOf { 0.dp }

@Composable
internal fun pageBottomSpace(keyboard: Boolean, dockHeightPx: Int): Dp {
    if (keyboard) return 0.dp
    val pane = LocalPane.current
    val density = LocalDensity.current
    if (pane.useRail) {
        val bottom = WindowInsets.safeDrawing.getBottom(density) - pane.margins.getBottom(density)
        return with(density) { bottom.coerceAtLeast(0).toDp() } + DockCapsuleHeight + 12.dp
    }
    val overlap = if (pane.short) 0.dp else DockCapsuleEmbed
    return (with(density) { dockHeightPx.toDp() } - overlap).coerceAtLeast(0.dp)
}

@Composable
fun rememberPageScrollPadding(extraTop: Dp = 68.dp, extraBottom: Dp = 12.dp): PaddingValues =
    PaddingValues(top = rememberPageTopInset(extraTop), bottom = rememberPageBottomInset(extraBottom))

@Composable
fun rememberPageTopInset(extraTop: Dp = 68.dp): Dp {
    val density = LocalDensity.current
    val top = (WindowInsets.safeDrawing.getTop(density) - LocalPane.current.margins.getTop(density)).coerceAtLeast(0)
    return with(density) { top.toDp() } + when {
        hidePageHeader() -> 4.dp
        LocalPane.current.landscape -> minOf(extraTop, 56.dp)
        else -> extraTop
    }
}

@Composable
fun rememberPageBottomInset(extraBottom: Dp = 12.dp): Dp {
    val dock = LocalPageDockHeight.current
    // 有底栏时内容直接延伸到导航栏上沿，让播放胶囊上半部能取景到模糊内容；无底栏时保留呼吸感。
    return if (dock > 0.dp) dock else extraBottom
}

/** 将普通 ScrollState 滚动同步至悬浮液态玻璃取景器，并按 dp 归一化驱动底栏下滑融合状态。 */
@Composable
fun SyncLiquidGlassScroll(scrollState: ScrollState) {
    val notify = LocalBackdropScrollNotifier.current
    val reportDockScroll = LocalDockScrollReporter.current
    val density = LocalDensity.current.density.coerceAtLeast(1f)
    if (notify == null && reportDockScroll == null) return
    LaunchedEffect(scrollState, notify, reportDockScroll, density) {
        var prev = scrollState.value
        snapshotFlow {
            Triple(scrollState.value, scrollState.maxValue, scrollState.isScrollInProgress)
        }.collect { (value, maxValue, isScrolling) ->
            notify?.invoke()
            if (reportDockScroll != null) {
                val deltaPx = (value - prev).toFloat()
                prev = value
                reportDockScroll(
                    DockScrollEvent(
                        distanceFromTopDp = value / density,
                        deltaDp = deltaPx / density,
                        isScrolling = isScrolling,
                        atBottomEdge = maxValue > 0 && value >= maxValue,
                    ),
                )
            }
        }
    }
}

// 抽屉和胶囊共用同一套亮度补偿与边缘阴影。
internal const val LIGHT_GLASS_AGSL = """
    float3 lightGlass(float3 rgb, float luma, float tint, float edgeDp) {
        // 深色封面上增加遮光，亮部保留透色。只在窄边缘极轻压暗以自然收边。
        float veil = clamp(tint + 0.18 * (1.0 - luma), 0.58, 0.84);
        float shade = (1.0 - smoothstep(0.0, 1.8, edgeDp)) * 0.042;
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
            // 深色通透液态水晶：按请求透光度随底色冷暖透彩，高亮封面柔和护字
            float adaptiveShade = clamp(0.26 + uTintAlpha * 0.92 + 0.14 * smoothstep(0.32, 0.88, luma), 0.46, 0.88);
            float3 obsidianTint = float3(0.050, 0.055, 0.070);
            rgb = mix(rgb, obsidianTint, adaptiveShade);
            rgb += float3(0.018, 0.022, 0.030) * (1.0 - bevelSlope * 0.5);
        }

        // 极柔和随色微光过渡（大幅弱化白边，顺应背景色调，去掉生硬发白描边感）
        float softRim = smoothstep(2.4 * uPxPerDp, 0.55 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.45 * uPxPerDp, edgeDistPx);
        float2 lightDir = normalize(float2(-0.74, -0.67));
        float specularMask = 0.04 + pow(max(dot(n, lightDir), 0.0), 3.0) * 0.40 + pow(max(dot(n, -lightDir), 0.0), 3.6) * 0.14;
        float3 envLight = mix(float3(0.88, 0.91, 0.96), clamp(rgb * 1.45 + 0.10, 0.0, 1.0), 0.78);
        float rimPower = (uIsLight > 0.5 ? 0.15 : 0.10);
        rgb += envLight * (softRim * specularMask * rimPower);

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
