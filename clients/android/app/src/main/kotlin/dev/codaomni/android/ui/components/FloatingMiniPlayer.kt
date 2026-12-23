// Android 悬浮液态玻璃可展开/收起播放胶囊：恒定高度单 SDF 实景折射延展、封面圆-方共享形变与零跳动灵动岛级丝滑过渡。

package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.SongModel
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.roundToInt
import kotlin.math.sin

/** OriginOS 7 / iOS 26 流体水珠双质点实时背景折射着色器：体积守恒液腰收缩、弯月面张力形变、流动色散光波与零裁切弹性回弹。 */
private const val MINI_PLAYER_CAPSULE_AGSL = """
uniform shader uInput;
uniform float2 uSize;
uniform float2 uPillCenter;
uniform float2 uPillHalf;
uniform float uPillR;
uniform float uExpand;
uniform float uTension;
uniform float uBounce;
uniform float uIsLight;
uniform float uTintAlpha;
uniform float uSaturation;
uniform float uPxPerDp;
uniform float uBevelPx;
uniform float uRefractPx;
uniform float uDispersionPx;
uniform float uPressGlow;

float dropletSdf(float2 p, float2 b, float r) {
    // 沿水平轴计算 0..1 归一化位置：展开时左缘冲出、中间液腰向内微收；收起时右侧收束成珠
    float halfW = max(b.x, 1.0);
    float normX = clamp((p.x + halfW) / (2.0 * halfW), 0.0, 1.0);
    float absT = clamp(abs(uTension), 0.0, 0.55);
    float motion = smoothstep(0.005, 0.28, absT);

    // 1. 泊松体积守恒液腰收缩（纯向内收缩，绝不向外撑破高度上限）
    float bell = sin(normX * 3.1415926);
    float waistPinch = (bell * bell) * absT * 13.5 * uPxPerDp * smoothstep(0.08, 0.45, uExpand);

    // 2. 水滴前端饱满、尾端微倾的液面张力非对称曲线（展开向左膨、收起向右聚）
    float flowBias = clamp(uTension * 2.4, -1.0, 1.0);
    float meniscus = flowBias * (0.5 - normX) * 3.0 * uPxPerDp * motion;

    // 3. 落位弹性微呼吸（控制在上下 4dp 安全余量内，灵动如水珠落定且无高度跳变）
    float bounceDy = clamp(-uBounce * 11.0, -2.4, 2.4) * uPxPerDp;

    float localHalfH = clamp(b.y - waistPinch + meniscus + bounceDy, b.y * 0.62, b.y + 2.8 * uPxPerDp);
    float localR = min(r, localHalfH);
    float2 q = abs(p) - max(float2(b.x, localHalfH) - float2(localR), float2(0.0));
    return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - localR;
}

half4 main(float2 fragCoord) {
    float2 localP = fragCoord - uPillCenter;
    float d = dropletSdf(localP, uPillHalf, uPillR);
    float bodyAlpha = smoothstep(1.05, -0.95, d);
    if (bodyAlpha <= 0.002) {
        return half4(0.0);
    }

    float eps = 1.05;
    float gx = dropletSdf(localP + float2(eps, 0.0), uPillHalf, uPillR) - dropletSdf(localP - float2(eps, 0.0), uPillHalf, uPillR);
    float gy = dropletSdf(localP + float2(0.0, eps), uPillHalf, uPillR) - dropletSdf(localP - float2(0.0, eps), uPillHalf, uPillR);
    float2 g = float2(gx, gy);
    float gLen = length(g);
    float2 n = (gLen > 0.0001) ? (g / gLen) : float2(0.0, -1.0);

    float motionWave = clamp(abs(uTension) * 3.4, 0.0, 1.0);
    float edgeDistPx = max(-d, 0.0);
    float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
    float bevelSlope = pow(1.0 - inset, 2.5);
    float dynRefract = uRefractPx + 4.2 * uPxPerDp * motionWave;
    float dynDisp = uDispersionPx + 1.05 * uPxPerDp * motionWave;
    float2 samplePos = fragCoord - n * (bevelSlope * dynRefract);
    float2 disp = n * (bevelSlope * dynDisp);
    float2 maxC = max(uSize - float2(1.0), float2(0.0));

    float rCh = uInput.eval(clamp(samplePos - disp, float2(0.0), maxC)).r;
    float gCh = uInput.eval(clamp(samplePos,        float2(0.0), maxC)).g;
    float bCh = uInput.eval(clamp(samplePos + disp, float2(0.0), maxC)).b;
    float3 rgb = float3(rCh, gCh, bCh);

    float luma = dot(rgb, float3(0.299, 0.587, 0.114));
    float satBoost = mix(1.0, uSaturation, smoothstep(0.05, 0.28, luma));
    rgb = clamp(mix(float3(luma), rgb, satBoost), 0.0, 1.0);

    if (uIsLight > 0.5) {
        float adaptiveVeil = clamp(uTintAlpha + 0.22 * (1.0 - luma), 0.16, 0.46);
        rgb = mix(rgb, float3(0.968, 0.974, 0.986), adaptiveVeil);
        float rimShade = smoothstep(1.3 * uPxPerDp, 0.0, edgeDistPx) * 0.045;
        rgb -= float3(rimShade);
    } else {
        float adaptiveShade = clamp(uTintAlpha + 0.24 * smoothstep(0.32, 0.88, luma), 0.16, 0.46);
        rgb = mix(rgb, float3(0.050, 0.055, 0.070), adaptiveShade);
        rgb += float3(0.018, 0.022, 0.030) * (1.0 - bevelSlope * 0.5);
    }

    float crispRim = smoothstep(1.35 * uPxPerDp, 0.45 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.35 * uPxPerDp, edgeDistPx);
    float2 lightDir = normalize(float2(-0.74, -0.67));
    float specularMask = 0.14 + pow(max(dot(n, lightDir), 0.0), 4.6) * 0.88 + pow(max(dot(n, -lightDir), 0.0), 5.6) * 0.52;
    float3 envLight = mix(float3(0.92, 0.95, 1.0), clamp(rgb * 1.45 + 0.22, 0.0, 1.0), 0.55);
    float rimPower = ((uIsLight > 0.5) ? 0.36 : 0.23) + 0.14 * motionWave;
    rgb += envLight * (crispRim * specularMask * rimPower);

    // 随水流方向掠过的液面焦散高光波（展开向左涌动、收起向右回聚）
    float normX = clamp((localP.x + max(uPillHalf.x, 1.0)) / max(2.0 * uPillHalf.x, 1.0), 0.0, 1.0);
    float waveFront = (uTension >= 0.0) ? (1.0 - clamp(uExpand, 0.0, 1.0)) : clamp(uExpand, 0.0, 1.0);
    float causticBand = exp(-pow((normX - waveFront) * 4.2, 2.0)) * motionWave;
    float sheenSweep = (bevelSlope * 0.08 + causticBand * 0.13) * motionWave;
    float pressBoost = uPressGlow * (1.0 - bevelSlope * 0.5) * ((uIsLight > 0.5) ? 0.14 : 0.11);
    rgb = clamp(rgb + float3(sheenSweep + pressBoost), 0.0, 1.0);

    return half4(half3(rgb * bodyAlpha), half(bodyAlpha));
}
"""

@Composable
fun FloatingMiniPlayer(
    song: SongModel?,
    artwork: ImageBitmap?,
    isPlaying: Boolean,
    isLoading: Boolean = false,
    expanded: Boolean = true,
    onToggleExpanded: () -> Unit = {},
    onOpenNowPlaying: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onOpenQueue: () -> Unit = {},
    isLight: Boolean = false,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val density = LocalDensity.current
    val backdrop = LocalLiquidGlassBackdrop.current
    var myOriginInRoot by remember { mutableStateOf(Offset.Unspecified) }

    val capsuleInteraction = remember { MutableInteractionSource() }
    val capsulePressed by capsuleInteraction.collectIsPressedAsState()
    val pressGlow by animateFloatAsState(
        targetValue = if (capsulePressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 440f),
        label = "miniCapsuleGlow",
    )
    // 仅轻微向内压缩反馈（绝不放大撑破容器边界或造成高度跳变）
    val pressScale by animateFloatAsState(
        targetValue = if (capsulePressed && !expanded) 0.955f else 1f,
        animationSpec = spring(dampingRatio = 0.78f, stiffness = 480f),
        label = "miniCapsulePressScale",
    )

    // 双质点流体水珠耦合弹簧：前沿轻快灵动弹射 + 尾端黏性表面张力拖尾，兼具水滴拉扯灵动感与零高度跳变
    val leadRaw by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.62f, stiffness = 310f),
        label = "miniCapsuleLead",
    )
    val trailRaw by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.68f, stiffness = 185f),
        label = "miniCapsuleTrail",
    )
    val p = leadRaw.coerceIn(0f, 1f)
    val liquidTension = (leadRaw - trailRaw).coerceIn(-0.55f, 0.55f)
    val liquidBounce = (leadRaw - p).coerceIn(-0.18f, 0.18f)

    // 收起态旋转黑胶角度，展开时归零自然回正为方形专辑封面
    val spinTransition = rememberInfiniteTransition(label = "miniVinylSpin")
    val vinylAngle by spinTransition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(16_000, easing = LinearEasing), RepeatMode.Restart),
        label = "miniVinylAngle",
    )
    var frozenVinylAngle by remember { mutableFloatStateOf(0f) }
    val rawVinylAngle = if (isPlaying && song != null && p < 0.35f) {
        frozenVinylAngle = vinylAngle
        vinylAngle
    } else {
        frozenVinylAngle
    }
    val shownCoverRotation = if (p < 0.05f) rawVinylAngle else rawVinylAngle * (1f - ((p - 0.05f) / 0.35f).coerceIn(0f, 1f))

    // 56dp 几何胶囊主体 + 上下各 4dp 水珠呼吸安全余量（总容器 64dp，弹性微呼吸零裁切零跳变）
    val containerHeightDp = 64.dp
    val capsuleHeightDp = 56.dp
    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    val capsuleShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(MINI_PLAYER_CAPSULE_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    val swipeCollapseThresholdPx = with(density) { 42.dp.toPx() }
    val swipeExpandThresholdPx = with(density) { 24.dp.toPx() }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .height(containerHeightDp)
            .onGloballyPositioned { coords -> myOriginInRoot = coords.positionInRoot() }
            .drawBehind {
                val w = size.width
                val h = size.height
                if (w < 2f || h < 2f) return@drawBehind

                val pillHalfH = (capsuleHeightDp.toPx() * 0.5f * pressScale).coerceAtMost(h * 0.5f - 0.5f)
                val minWidthPx = (capsuleHeightDp.toPx() * pressScale).coerceAtMost(w)
                val pillW = minWidthPx + (w - minWidthPx) * p
                val pillHalfW = (pillW * 0.5f).coerceAtLeast(pillHalfH)
                val pillCx = w - pillHalfW
                val cy = h * 0.5f

                if (
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    backdrop != null &&
                    blurLayer != null &&
                    lensLayer != null &&
                    capsuleShader != null &&
                    myOriginInRoot != Offset.Unspecified &&
                    backdrop.sizePx.width >= 2
                ) {
                    @Suppress("UNUSED_VARIABLE")
                    val rev = backdrop.revision
                    val relX = myOriginInRoot.x - backdrop.originInRoot.x
                    val relY = myOriginInRoot.y - backdrop.originInRoot.y
                    val blurRadiusPx = (if (isLight) 10.dp else 11.5.dp).toPx()
                    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(14)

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

                    capsuleShader.setFloatUniform("uSize", w, h)
                    capsuleShader.setFloatUniform("uPillCenter", pillCx, cy)
                    capsuleShader.setFloatUniform("uPillHalf", pillHalfW, pillHalfH)
                    capsuleShader.setFloatUniform("uPillR", pillHalfH)
                    capsuleShader.setFloatUniform("uExpand", p)
                    capsuleShader.setFloatUniform("uTension", liquidTension)
                    capsuleShader.setFloatUniform("uBounce", liquidBounce)
                    capsuleShader.setFloatUniform("uIsLight", if (isLight) 1f else 0f)
                    capsuleShader.setFloatUniform("uTintAlpha", if (isLight) 0.26f else 0.24f)
                    capsuleShader.setFloatUniform("uSaturation", if (isLight) 1.32f else 1.38f)
                    capsuleShader.setFloatUniform("uPxPerDp", this.density)
                    capsuleShader.setFloatUniform("uBevelPx", 7.5.dp.toPx())
                    capsuleShader.setFloatUniform("uRefractPx", 6.5.dp.toPx())
                    capsuleShader.setFloatUniform("uDispersionPx", 0.75.dp.toPx())
                    capsuleShader.setFloatUniform("uPressGlow", pressGlow)

                    lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                        capsuleShader,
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
                        cornerRadius = CornerRadius(pillHalfH, pillHalfH),
                    )
                }
            },
        contentAlignment = Alignment.CenterEnd,
    ) {
        val animatedWidthDp = lerp(capsuleHeightDp, maxWidth, p)
        val detailsAlpha = ((p - 0.30f) / 0.70f).coerceIn(0f, 1f)
        val detailsSlidePx = with(density) { (1f - detailsAlpha) * 14.dp.toPx() }
        val vinylHoleAlpha = (1f - p * 3.2f).coerceIn(0f, 1f)
        val coverCornerDp = lerp(20.dp, 10.dp, p)
        val coverStartPad = lerp(8.dp, 10.dp, p)
        val dropletStretch = kotlin.math.abs(liquidTension).coerceIn(0f, 0.45f)
        val contentScaleX = pressScale * (1f + dropletStretch * 0.08f)
        val contentScaleY = pressScale * (1f - dropletStretch * 0.055f - liquidBounce * 0.14f)

        // 严格裁切在当前动态胶囊宽度内的统一内容槽：收起态仅拦截右侧 56dp 水珠热区，左侧 100% 透传给底层页面
        Box(
            modifier = Modifier
                .width(animatedWidthDp)
                .height(capsuleHeightDp)
                .graphicsLayer {
                    scaleX = contentScaleX
                    scaleY = contentScaleY
                }
                .clip(RoundedCornerShape(99.dp))
                .semantics {
                    contentDescription = if (expanded) (song?.title ?: "未在播放") else "展开播放胶囊"
                }
                .pointerInput(expanded, swipeCollapseThresholdPx, swipeExpandThresholdPx) {
                    var dxSum = 0f
                    detectHorizontalDragGestures(
                        onDragStart = { dxSum = 0f },
                        onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                        onDragEnd = {
                            if (expanded && dxSum > swipeCollapseThresholdPx) onToggleExpanded()
                            else if (!expanded && dxSum < -swipeExpandThresholdPx) onToggleExpanded()
                        },
                    )
                }
                .clickable(
                    interactionSource = capsuleInteraction,
                    indication = null,
                    onClick = { if (expanded) onOpenNowPlaying() else onToggleExpanded() },
                ),
            contentAlignment = Alignment.CenterStart,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(start = coverStartPad, end = if (p > 0.25f) 6.dp else 0.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // 共享专辑封面：随胶囊左缘平滑横移并从圆形黑胶自然形变为连续圆角方封
                Box(
                    modifier = Modifier.size(40.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .graphicsLayer { rotationZ = shownCoverRotation }
                            .clip(IosSquircleShape(coverCornerDp))
                            .background(if (isLight) Color(0xFFEAEBF0) else Color(0xFF1A1B20)),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (artwork != null && song != null) {
                            Image(
                                bitmap = artwork,
                                contentDescription = song.title,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.fillMaxSize(),
                            )
                            if (vinylHoleAlpha > 0.02f) {
                                Box(
                                    modifier = Modifier
                                        .size(8.dp)
                                        .graphicsLayer { alpha = vinylHoleAlpha }
                                        .clip(CircleShape)
                                        .background(if (isLight) Color(0xE6F7F8FC) else Color(0xD812141B)),
                                )
                            }
                        } else {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.MusicNote,
                                tint = if (expanded) spec.mutedInk else spec.foregroundInk,
                                size = 19.dp,
                            )
                        }
                    }

                    if (isPlaying && song != null && vinylHoleAlpha > 0.05f) {
                        Box(
                            modifier = Modifier
                                .align(Alignment.TopEnd)
                                .offset(x = 2.dp, y = (-2).dp)
                                .graphicsLayer { alpha = vinylHoleAlpha }
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(Color(0xFFFA2D48)),
                        )
                    }
                }

                if (detailsAlpha > 0.01f) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .graphicsLayer {
                                alpha = detailsAlpha
                                translationX = detailsSlidePx
                            },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Spacer(modifier = Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = song?.title ?: "未在播放",
                                color = if (song != null) spec.foregroundInk else spec.secondaryInk,
                                fontSize = 13.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = song?.artistText ?: "轻点主页曲目开始聆听",
                                color = spec.mutedInk,
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        IconButton(onClick = onTogglePlay, enabled = expanded, modifier = Modifier.size(36.dp)) {
                            if (isLoading && song != null) {
                                CircularProgressIndicator(
                                    color = spec.foregroundInk,
                                    strokeWidth = 2.dp,
                                    modifier = Modifier.size(17.dp),
                                )
                            } else {
                                CodaSfIcon(
                                    glyph = if (isPlaying && song != null) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                                    contentDescription = "播放暂停",
                                    tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                                    size = 19.dp,
                                    modifier = Modifier.offset(x = if (isPlaying && song != null) 0.dp else 1.dp),
                                )
                            }
                        }
                        IconButton(onClick = onNext, enabled = expanded, modifier = Modifier.size(34.dp)) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Forward,
                                contentDescription = "下一首",
                                tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                                size = 19.dp,
                            )
                        }
                        IconButton(onClick = onOpenQueue, enabled = expanded, modifier = Modifier.size(32.dp)) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.Queue,
                                contentDescription = "播放列表",
                                tint = spec.secondaryInk,
                                size = 17.dp,
                            )
                        }
                        IconButton(onClick = onToggleExpanded, enabled = expanded, modifier = Modifier.size(30.dp)) {
                            CodaSfIcon(
                                glyph = CodaSfGlyph.ChevronRight,
                                contentDescription = "收起播放胶囊",
                                tint = spec.mutedInk,
                                size = 14.dp,
                            )
                        }
                    }
                }
            }
        }
    }
}
