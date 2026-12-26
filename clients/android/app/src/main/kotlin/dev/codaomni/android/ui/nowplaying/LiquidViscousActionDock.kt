// Android 正在播放页水状黏性液态玻璃横向展开菜单：OriginOS 7 真实背景折射 Metaball SDF 水滴（收起态严格 42dp 对称、彻底零白边）。

package dev.codaomni.android.ui.nowplaying

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LocalLiquidGlassBackdrop
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** AGSL 实时背景折射 Metaball 水滴着色器：沿三液滴平滑最小距离场梯度折射流光背景，仅左上斜角柔光、彻底无死白环。 */
private const val LIQUID_METABALL_REFRACT_AGSL = """
uniform shader uInput;
uniform float2 uSize;
uniform float2 uC0;
uniform float2 uC1;
uniform float2 uC2;
uniform float uR0;
uniform float uR1;
uniform float uR2;
uniform float uSmooth;
uniform float uExpand;
uniform float uPxPerDp;
uniform float uBevelPx;
uniform float uRefractPx;
uniform float uPressGlow;

float smin(float a, float b, float k) {
    if (k <= 0.05) return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float metaballSdf(float2 p) {
    float d = length(p - uC0) - uR0;
    if (uR1 > 0.5) {
        float d1 = length(p - uC1) - uR1;
        d = smin(d, d1, uSmooth);
    }
    if (uR2 > 0.5) {
        float d2 = length(p - uC2) - uR2;
        d = smin(d, d2, uSmooth);
    }
    return d;
}

half4 main(float2 fragCoord) {
    float d = metaballSdf(fragCoord);
    float bodyAlpha = smoothstep(1.15, -1.05, d);
    if (bodyAlpha <= 0.002) {
        return half4(0.0);
    }

    // 数值梯度求真实水滴 2D 外法线
    float eps = 1.25;
    float gx = metaballSdf(fragCoord + float2(eps, 0.0)) - metaballSdf(fragCoord - float2(eps, 0.0));
    float gy = metaballSdf(fragCoord + float2(0.0, eps)) - metaballSdf(fragCoord - float2(0.0, eps));
    float2 g = float2(gx, gy);
    float gLen = length(g);
    float2 n = (gLen > 0.0001) ? (g / gLen) : float2(0.0, -1.0);

    // 紧凑凸面液滴折射与微色散（完全沿 Metaball 拉丝曲线实时弯曲背景）
    float edgeDistPx = max(-d, 0.0);
    float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
    float bevelSlope = pow(1.0 - inset, 2.8);
    float2 samplePos = fragCoord - n * (bevelSlope * uRefractPx);
    float2 disp = n * (bevelSlope * 0.75 * uPxPerDp);
    float2 maxC = max(uSize - float2(1.0), float2(0.0));

    float rCh = uInput.eval(clamp(samplePos - disp, float2(0.0), maxC)).r;
    float gCh = uInput.eval(clamp(samplePos,        float2(0.0), maxC)).g;
    float bCh = uInput.eval(clamp(samplePos + disp, float2(0.0), maxC)).b;
    float3 rgb = float3(rCh, gCh, bCh);

    // OriginOS 7 动态透彩着色：保留鲜活流光色彩 + 柔和深色透亮玻璃体
    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    rgb = clamp(mix(float3(luma), rgb, 1.36), 0.0, 1.0);
    float adaptiveShade = clamp(0.18 + 0.22 * smoothstep(0.34, 0.88, luma), 0.16, 0.42);
    rgb = mix(rgb, float3(0.055, 0.060, 0.078), adaptiveShade);
    rgb += float3(0.032, 0.036, 0.046) * (1.0 - bevelSlope * 0.45);

    // 纤锐 1dp 45° 斜角物理边缘光（与左侧歌词球 100% 同款宝石切面光学，零粗糊白边）
    float crispRim = smoothstep(1.35 * uPxPerDp, 0.45 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.35 * uPxPerDp, edgeDistPx);
    float2 lightDir = normalize(float2(-0.74, -0.67));
    float specularMask = 0.12 + pow(max(dot(n, lightDir), 0.0), 5.0) * 0.88 + pow(max(dot(n, -lightDir), 0.0), 6.0) * 0.48;
    float3 envLight = mix(float3(0.92, 0.95, 1.0), clamp(rgb * 1.45 + 0.22, 0.0, 1.0), 0.55);
    rgb += envLight * (crispRim * specularMask * 0.24);

    // 拉丝过渡期极微水膜张力流光 + 点触弥散光
    float glow = uPressGlow * (1.0 - bevelSlope) * 0.14 + sin(clamp(uExpand, 0.0, 1.0) * 3.14159) * bevelSlope * 0.05;
    rgb = clamp(rgb + float3(glow), 0.0, 1.0);

    return half4(half3(rgb * bodyAlpha), half(bodyAlpha));
}
"""

/** 无背景取景时的轻量 AGSL 液滴回退着色器（严格对称 42dp、零死白描边）。 */
private const val LIQUID_METABALL_PLAIN_AGSL = """
uniform float2 uC0;
uniform float2 uC1;
uniform float2 uC2;
uniform float uR0;
uniform float uR1;
uniform float uR2;
uniform float uSmooth;

float smin(float a, float b, float k) {
    if (k <= 0.05) return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

half4 main(float2 fragCoord) {
    float d = length(fragCoord - uC0) - uR0;
    if (uR1 > 0.5) d = smin(d, length(fragCoord - uC1) - uR1, uSmooth);
    if (uR2 > 0.5) d = smin(d, length(fragCoord - uC2) - uR2, uSmooth);
    float bodyAlpha = smoothstep(1.15, -1.05, d);
    if (bodyAlpha <= 0.002) return half4(0.0);
    float ny = clamp((fragCoord.y - uC0.y) / max(uR0, 1.0), -1.0, 1.0);
    float sheen = smoothstep(0.25, -1.0, ny) * 0.07;
    float a = clamp((0.12 + sheen) * bodyAlpha, 0.0, 0.28);
    return half4(half3(a), half(a));
}
"""

/** 右下角水状黏性展开功能球：收起态严格 42dp 与左歌词球对称、彻底无白边，展开时折射背景拉丝水滴。 */
@Composable
internal fun LiquidViscousActionDock(
    expanded: Boolean,
    commentBadge: String,
    commentsActive: Boolean,
    queueActive: Boolean,
    onToggleExpanded: () -> Unit,
    onOpenComments: () -> Unit,
    onOpenQueue: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val backdrop = LocalLiquidGlassBackdrop.current.takeIf { dev.codaomni.android.ui.components.LocalMotion.current }
    var myOriginInRoot by remember { mutableStateOf(Offset.Unspecified) }
    val anchorInteraction = remember { MutableInteractionSource() }
    val anchorPressed by anchorInteraction.collectIsPressedAsState()
    val pressGlowState = animateFloatAsState(
        targetValue = if (anchorPressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "viscousPressGlow",
    )
    val anchorScaleState = animateFloatAsState(
        targetValue = if (anchorPressed) 1.07f else 1f,
        animationSpec = spring(dampingRatio = 0.72f, stiffness = 420f),
        visibilityThreshold = 0.0005f,
        label = "viscousAnchorScale",
    )

    val expandState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.76f, stiffness = 270f),
        visibilityThreshold = 0.0005f,
        label = "viscousDockExpand",
    )
    val secondDropletState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.74f, stiffness = 215f),
        visibilityThreshold = 0.0005f,
        label = "viscousSecondDroplet",
    )

    val containerWidthDp = 172.dp
    val containerHeightDp = 54.dp
    val orbSizeDp = 42.dp
    val stepDp = 56.dp

    val widthPx = with(density) { containerWidthDp.toPx() }
    val heightPx = with(density) { containerHeightDp.toPx() }
    val orbRadiusPx = with(density) { (orbSizeDp / 2).toPx() }
    val stepPx = with(density) { stepDp.toPx() }
    val anchorCx = widthPx - orbRadiusPx - with(density) { 4.dp.toPx() }
    val cy = heightPx * 0.5f
    val badgeTopOffsetPx = with(density) { 4.dp.toPx() }

    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    var lastBlurKey by remember { mutableStateOf("") }
    val refractShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_METABALL_REFRACT_AGSL) }.getOrNull()
        } else {
            null
        }
    }
    val plainShader = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_METABALL_PLAIN_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    Box(
        modifier = modifier
            .width(containerWidthDp)
            .height(containerHeightDp)
            .onGloballyPositioned { coords -> myOriginInRoot = coords.positionInRoot() }
            .drawBehind {
                val p1 = expandState.value.coerceIn(0f, 1.10f)
                val p2 = secondDropletState.value.coerceIn(0f, 1.10f)
                val clampedP1 = p1.coerceIn(0f, 1f)
                val clampedP2 = p2.coerceIn(0f, 1f)
                val c1x = anchorCx - stepPx * p1
                val c2x = anchorCx - stepPx * 2f * p2
                val pullTension = sin((clampedP1 * PI).toFloat()).coerceAtLeast(0f)
                val r0 = orbRadiusPx * anchorScaleState.value * (1f - 0.045f * pullTension)
                val r1 = if (clampedP1 > 0.015f) orbRadiusPx * (0.28f + 0.72f * clampedP1) else 0f
                val r2 = if (clampedP2 > 0.015f) orbRadiusPx * (0.24f + 0.76f * clampedP2) else 0f
                val smoothK = (24f * pullTension).dp.toPx()

                val w = size.width.roundToInt()
                val h = size.height.roundToInt()
                if (
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    backdrop != null &&
                    blurLayer != null &&
                    lensLayer != null &&
                    refractShader != null &&
                    myOriginInRoot != Offset.Unspecified &&
                    backdrop.sizePx.width >= 2 &&
                    w >= 2 &&
                    h >= 2
                ) {
                    val rev = backdrop.revision
                    val relX = myOriginInRoot.x - backdrop.originInRoot.x
                    val relY = myOriginInRoot.y - backdrop.originInRoot.y
                    val blurRadiusPx = 10.dp.toPx()
                    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(14)

                    val blurKey = "$rev:${backdrop.sizePx.width}x${backdrop.sizePx.height}:${w}x${h}:${relX.roundToInt()},${relY.roundToInt()}"
                    if (lastBlurKey != blurKey) {
                        lastBlurKey = blurKey
                        blurLayer.renderEffect = RenderEffect.createBlurEffect(
                            blurRadiusPx,
                            blurRadiusPx,
                            Shader.TileMode.CLAMP,
                        ).asComposeRenderEffect()
                        blurLayer.record(size = IntSize(w + bleedPx * 2, h + bleedPx * 2)) {
                            drawRect(color = Color(0xFF10121A))
                            translate(left = bleedPx - relX, top = bleedPx - relY) {
                                drawLayer(backdrop.layer)
                            }
                        }
                    }

                    refractShader.setFloatUniform("uSize", size.width, size.height)
                    refractShader.setFloatUniform("uC0", anchorCx, cy)
                    refractShader.setFloatUniform("uC1", c1x, cy)
                    refractShader.setFloatUniform("uC2", c2x, cy)
                    refractShader.setFloatUniform("uR0", r0)
                    refractShader.setFloatUniform("uR1", r1)
                    refractShader.setFloatUniform("uR2", r2)
                    refractShader.setFloatUniform("uSmooth", smoothK)
                    refractShader.setFloatUniform("uExpand", clampedP1)
                    refractShader.setFloatUniform("uPxPerDp", this.density)
                    refractShader.setFloatUniform("uBevelPx", 7.0.dp.toPx())
                    refractShader.setFloatUniform("uRefractPx", 6.0.dp.toPx())
                    refractShader.setFloatUniform("uPressGlow", pressGlowState.value)

                    lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                        refractShader,
                        "uInput",
                    ).asComposeRenderEffect()
                    lensLayer.record(size = IntSize(w, h)) {
                        translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                            drawLayer(blurLayer)
                        }
                    }
                    drawLayer(lensLayer)
                } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && plainShader != null) {
                    plainShader.setFloatUniform("uC0", anchorCx, cy)
                    plainShader.setFloatUniform("uC1", c1x, cy)
                    plainShader.setFloatUniform("uC2", c2x, cy)
                    plainShader.setFloatUniform("uR0", r0)
                    plainShader.setFloatUniform("uR1", r1)
                    plainShader.setFloatUniform("uR2", r2)
                    plainShader.setFloatUniform("uSmooth", smoothK)
                    drawRect(brush = ShaderBrush(plainShader))
                } else {
                    drawFallbackViscousDroplets(
                        anchorCx = anchorCx,
                        c1x = c1x,
                        c2x = c2x,
                        cy = cy,
                        r0 = r0,
                        r1 = r1,
                        r2 = r2,
                        tension = pullTension,
                    )
                }
            },
    ) {
        Box(
            modifier = Modifier
                .offset {
                    val p2 = secondDropletState.value.coerceIn(0f, 1.10f)
                    IntOffset(
                        x = (anchorCx - stepPx * 2f * p2 - orbRadiusPx).roundToInt(),
                        y = (cy - orbRadiusPx).roundToInt(),
                    )
                }
                .size(orbSizeDp)
                .graphicsLayer {
                    val cp2 = secondDropletState.value.coerceIn(0f, 1f)
                    val s = (0.55f + 0.45f * cp2).coerceIn(0f, 1.08f)
                    alpha = ((cp2 - 0.12f) / 0.88f).coerceIn(0f, 1f)
                    scaleX = s
                    scaleY = s
                }
                .clip(CircleShape)
                .background(if (commentsActive) Color.White.copy(alpha = 0.88f) else Color.Transparent)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    enabled = expanded,
                    onClick = onOpenComments,
                ),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.Comments,
                contentDescription = "歌曲评论",
                tint = if (commentsActive) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                size = 18.dp,
            )
        }

        if (commentBadge.isNotEmpty()) {
            val badgeShape = IosSquircleShape(99.dp)
            Box(
                modifier = Modifier
                    .offset {
                        val p2 = secondDropletState.value.coerceIn(0f, 1.10f)
                        IntOffset(
                            x = (anchorCx - stepPx * 2f * p2 + orbRadiusPx * 0.22f).roundToInt(),
                            y = (cy - orbRadiusPx - badgeTopOffsetPx).roundToInt(),
                        )
                    }
                    .graphicsLayer {
                        val cp2 = secondDropletState.value.coerceIn(0f, 1f)
                        alpha = ((cp2 - 0.45f) / 0.55f).coerceIn(0f, 1f)
                    }
                    .clip(badgeShape)
                    .background(Color(0xE0181A22))
                    .padding(horizontal = 4.5.dp, vertical = 1.dp),
            ) {
                Text(
                    text = commentBadge,
                    color = Color.White,
                    fontSize = 8.5.sp,
                    fontWeight = FontWeight.Bold,
                    lineHeight = 10.sp,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }

        Box(
            modifier = Modifier
                .offset {
                    val p1 = expandState.value.coerceIn(0f, 1.10f)
                    IntOffset(
                        x = (anchorCx - stepPx * p1 - orbRadiusPx).roundToInt(),
                        y = (cy - orbRadiusPx).roundToInt(),
                    )
                }
                .size(orbSizeDp)
                .graphicsLayer {
                    val cp1 = expandState.value.coerceIn(0f, 1f)
                    val s = (0.55f + 0.45f * cp1).coerceIn(0f, 1.08f)
                    alpha = ((cp1 - 0.10f) / 0.90f).coerceIn(0f, 1f)
                    scaleX = s
                    scaleY = s
                }
                .clip(CircleShape)
                .background(if (queueActive) Color.White.copy(alpha = 0.88f) else Color.Transparent)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    enabled = expanded,
                    onClick = onOpenQueue,
                ),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.Queue,
                contentDescription = "待播队列",
                tint = if (queueActive) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                size = 18.dp,
            )
        }

        Box(
            modifier = Modifier
                .offset {
                    IntOffset(
                        x = (anchorCx - orbRadiusPx).roundToInt(),
                        y = (cy - orbRadiusPx).roundToInt(),
                    )
                }
                .size(orbSizeDp)
                .clip(CircleShape)
                .clickable(
                    interactionSource = anchorInteraction,
                    indication = null,
                    onClick = onToggleExpanded,
                ),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.More,
                contentDescription = "展开播放功能菜单",
                tint = Color.White.copy(alpha = 0.90f),
                size = 18.dp,
                modifier = Modifier.graphicsLayer {
                    val cp1 = expandState.value.coerceIn(0f, 1f)
                    rotationZ = cp1 * 90f
                    alpha = (1f - cp1 * 2f).coerceIn(0f, 1f)
                },
            )
            CodaSfIcon(
                glyph = CodaSfGlyph.Close,
                contentDescription = "收起播放功能菜单",
                tint = Color.White.copy(alpha = 0.92f),
                size = 15.dp,
                modifier = Modifier.graphicsLayer {
                    val cp1 = expandState.value.coerceIn(0f, 1f)
                    rotationZ = (cp1 - 1f) * 90f
                    alpha = ((cp1 - 0.5f) * 2f).coerceIn(0f, 1f)
                },
            )
        }
    }
}

/** Android 8–12 回退路径：无白边透明液珠 + 光滑内凹贝塞尔拉丝液桥。 */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawFallbackViscousDroplets(
    anchorCx: Float,
    c1x: Float,
    c2x: Float,
    cy: Float,
    r0: Float,
    r1: Float,
    r2: Float,
    tension: Float,
) {
    val fillBrush = Brush.verticalGradient(
        colors = listOf(Color.White.copy(alpha = 0.16f), Color.White.copy(alpha = 0.09f)),
    )
    val fillColor = Color.White.copy(alpha = 0.12f)

    fun drawBridge(ax: Float, ar: Float, bx: Float, br: Float) {
        if (ar < 1f || br < 1f) return
        val dist = abs(ax - bx)
        val maxSpan = (ar + br) * 1.45f
        if (dist <= 2f || dist >= maxSpan || tension < 0.04f) return
        val k = (1f - dist / maxSpan).coerceIn(0f, 1f)
        val midX = (ax + bx) * 0.5f
        val halfNeck = ((ar + br) * 0.26f * k * (0.4f + 0.6f * tension)).coerceAtLeast(1f)
        val leftX = minOf(ax, bx)
        val rightX = maxOf(ax, bx)
        val leftR = if (ax < bx) ar else br
        val rightR = if (ax < bx) br else ar
        val angle = (PI / 4.2).toFloat()
        val path = Path().apply {
            moveTo(leftX + leftR * cos(angle), cy - leftR * sin(angle))
            quadraticTo(midX, cy - halfNeck, rightX - rightR * cos(angle), cy - rightR * sin(angle))
            lineTo(rightX - rightR * cos(angle), cy + rightR * sin(angle))
            quadraticTo(midX, cy + halfNeck, leftX + leftR * cos(angle), cy + leftR * sin(angle))
            close()
        }
        drawPath(path, color = fillColor)
    }

    drawBridge(anchorCx, r0, c1x, r1)
    drawBridge(c1x, r1, c2x, r2)

    listOf(Triple(c2x, r2, true), Triple(c1x, r1, true), Triple(anchorCx, r0, false)).forEach { (cx, r, checkDist) ->
        if (r > 1f && (!checkDist || abs(cx - anchorCx) > 2f)) {
            drawCircle(brush = fillBrush, radius = r, center = Offset(cx, cy))
        }
    }
}
