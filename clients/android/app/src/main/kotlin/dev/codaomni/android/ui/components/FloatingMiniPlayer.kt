// Android 悬浮液态玻璃可展开/收起播放胶囊：零重组 GPU 驱动、Apple 灵动岛式分区编排与温润水珠实时背景折射。

package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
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
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.SongModel
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.roundToInt

/** OriginOS 7 / iOS 26 温润液态玻璃实时折射着色器：克制液腰表面张力、柔和弯月面微弧与单向掠过焦散光波。 */
private const val MINI_PLAYER_CAPSULE_AGSL = """
uniform shader uInput;
uniform float2 uSize;
uniform float2 uPillCenter;
uniform float2 uPillHalf;
uniform float uPillR;
uniform float uExpand;
uniform float uTension;
uniform float uFlowDir;
uniform float uIsLight;
uniform float uTintAlpha;
uniform float uSaturation;
uniform float uPxPerDp;
uniform float uBevelPx;
uniform float uRefractPx;
uniform float uDispersionPx;
uniform float uPressGlow;

float dropletSdf(float2 p, float2 b, float r) {
    float halfW = max(b.x, 1.0);
    float normX = clamp((p.x + halfW) / (2.0 * halfW), 0.0, 1.0);
    float absT = clamp(abs(uTension), 0.0, 0.35);
    float motion = smoothstep(0.001, 0.16, absT);

    // 1. 克制温润的泊松液腰微收（3.8dp 优雅弧度，既有水感又绝不变形为夸张哑铃）
    float bell = sin(normX * 3.1415926);
    float waistPinch = (bell * bell) * absT * 10.5 * uPxPerDp * smoothstep(0.10, 0.48, uExpand);

    // 2. 前端圆润、尾端微倾的自然弯月面张力弧
    float flowBias = clamp(uTension * 2.2, -1.0, 1.0);
    float meniscus = flowBias * (0.5 - normX) * 1.45 * uPxPerDp * motion;

    float localHalfH = clamp(b.y - waistPinch + meniscus, b.y * 0.84, b.y + 1.4 * uPxPerDp);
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

    float motionWave = smoothstep(0.001, 0.18, abs(uTension));
    float edgeDistPx = max(-d, 0.0);
    float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
    float bevelSlope = pow(1.0 - inset, 2.5);
    float dynRefract = uRefractPx + 3.2 * uPxPerDp * motionWave;
    float dynDisp = uDispersionPx + 0.85 * uPxPerDp * motionWave;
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
    float rimPower = ((uIsLight > 0.5) ? 0.36 : 0.23) + 0.12 * motionWave;
    rgb += envLight * (crispRim * specularMask * rimPower);

    float normX = clamp((localP.x + max(uPillHalf.x, 1.0)) / max(2.0 * uPillHalf.x, 1.0), 0.0, 1.0);
    float waveFront = (uFlowDir >= 0.0) ? (1.0 - clamp(uExpand, 0.0, 1.0)) : clamp(uExpand, 0.0, 1.0);
    float causticBand = exp(-pow((normX - waveFront) * 4.0, 2.0)) * motionWave;
    float sheenSweep = (bevelSlope * 0.065 + causticBand * 0.11) * motionWave;
    float pressBoost = uPressGlow * (1.0 - bevelSlope * 0.5) * ((uIsLight > 0.5) ? 0.14 : 0.11);
    rgb = clamp(rgb + float3(sheenSweep + pressBoost), 0.0, 1.0);

    return half4(half3(rgb * bodyAlpha), half(bodyAlpha));
}
"""

private fun smoothStep(edge0: Float, edge1: Float, x: Float): Float {
    val t = ((x - edge0) / (edge1 - edge0)).coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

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

    // 所有动画状态保持 State<Float> 引用、严禁在 Composable 主体解包读取：整段展开/收起过程 0 重组、0 布局重排，纯 GPU 满帧运行
    val pressGlowState = animateFloatAsState(
        targetValue = if (capsulePressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.92f, stiffness = 460f),
        visibilityThreshold = 0.001f,
        label = "miniCapsuleGlow",
    )
    val pressScaleState = animateFloatAsState(
        targetValue = if (capsulePressed && !expanded) 0.955f else 1f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 480f),
        visibilityThreshold = 0.0005f,
        label = "miniCapsulePressScale",
    )

    // Apple Dynamic Island 级温润耦合弹簧（dampingRatio = 0.84f 附带 ~0.8% 丝滑水珠缓冲，trail 临界阻尼零反向抖动，0.0002f 亚像素收尾）
    val leadState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 290f),
        visibilityThreshold = 0.0002f,
        label = "miniCapsuleLead",
    )
    val trailState = animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 155f),
        visibilityThreshold = 0.0002f,
        label = "miniCapsuleTrail",
    )

    // 连续递增黑胶旋转角（仅由 graphicsLayer 消费，0 重组，展开沿最短路径回正 0°）
    val vinylAngleState = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(isPlaying, song?.songKey, expanded) {
        var lastNs = 0L
        while (true) {
            withFrameNanos { nowNs ->
                if (lastNs == 0L) {
                    lastNs = nowNs
                    return@withFrameNanos
                }
                val dtSec = ((nowNs - lastNs) / 1_000_000_000f).coerceIn(0f, 0.05f)
                lastNs = nowNs
                val cur = vinylAngleState.floatValue
                if (!expanded && isPlaying && song != null) {
                    vinylAngleState.floatValue = (cur + dtSec * 22.5f) % 360f
                } else if (expanded && cur != 0f) {
                    val shortestDelta = if (cur > 180f) 360f - cur else -cur
                    val step = shortestDelta * (dtSec * 12f).coerceAtMost(1f)
                    vinylAngleState.floatValue = if (abs(shortestDelta) < 0.25f) 0f else ((cur + step) % 360f + 360f) % 360f
                }
            }
            if (expanded && vinylAngleState.floatValue == 0f) break
            if (!expanded && (!isPlaying || song == null)) break
        }
    }

    val containerHeightDp = 64.dp
    val capsuleHeightDp = 56.dp
    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    var lastBlurKey by remember { mutableStateOf("") }
    val capsuleShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(MINI_PLAYER_CAPSULE_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    val swipeCollapseThresholdPx = with(density) { 42.dp.toPx() }
    val swipeExpandThresholdPx = with(density) { 24.dp.toPx() }
    val flowDir = if (expanded) 1f else -1f

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .height(containerHeightDp)
            .onGloballyPositioned { coords -> myOriginInRoot = coords.positionInRoot() }
            .drawBehind {
                val w = size.width
                val h = size.height
                if (w < 2f || h < 2f) return@drawBehind

                val lead = leadState.value
                val trail = trailState.value
                val pressScale = pressScaleState.value
                val pressGlow = pressGlowState.value
                val p = lead.coerceIn(0f, 1f)
                val overExpand = (lead - 1f).coerceIn(0f, 0.05f)
                val overCollapse = (-lead).coerceIn(0f, 0.05f)
                val liquidTension = (lead - trail).coerceIn(-0.35f, 0.35f)

                val capsulePx = capsuleHeightDp.toPx().coerceAtMost(w)
                // 收起落珠时极轻度水平收束 + 垂直呼吸（±0.8dp），展开到位时极轻度纵向柔和回弹，绝不撞墙裁切
                val collapseSquishX = overCollapse * 110.dp.toPx()
                val cushionY = (overCollapse * 85.dp.toPx() - overExpand * 70.dp.toPx()).coerceIn(-1.2.dp.toPx(), 1.4.dp.toPx())
                val basePillW = (capsulePx + (w - capsulePx) * p - collapseSquishX).coerceIn(capsulePx * 0.90f, w)
                val pillHalfH = ((capsulePx * 0.5f + cushionY) * pressScale).coerceAtMost(h * 0.5f - 0.5f)
                val pillHalfW = (basePillW * 0.5f * pressScale).coerceAtLeast(pillHalfH)
                val pillCx = w - (capsulePx + (w - capsulePx) * p) * 0.5f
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
                    val rev = backdrop.revision
                    val relX = myOriginInRoot.x - backdrop.originInRoot.x
                    val relY = myOriginInRoot.y - backdrop.originInRoot.y
                    val blurRadiusPx = (if (isLight) 10.dp else 11.5.dp).toPx()
                    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(14)

                    val blurKey = "$rev:${backdrop.sizePx.width}x${backdrop.sizePx.height}:${w.roundToInt()}x${h.roundToInt()}:${relX.roundToInt()},${relY.roundToInt()}:$isLight"
                    if (lastBlurKey != blurKey) {
                        lastBlurKey = blurKey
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

                    capsuleShader.setFloatUniform("uSize", w, h)
                    capsuleShader.setFloatUniform("uPillCenter", pillCx, cy)
                    capsuleShader.setFloatUniform("uPillHalf", pillHalfW, pillHalfH)
                    capsuleShader.setFloatUniform("uPillR", pillHalfH)
                    capsuleShader.setFloatUniform("uExpand", p)
                    capsuleShader.setFloatUniform("uTension", liquidTension)
                    capsuleShader.setFloatUniform("uFlowDir", flowDir)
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
        val fullWidthPx = with(density) { maxWidth.toPx() }
        val capsulePx = with(density) { capsuleHeightDp.toPx() }
        val padCollapsedPx = with(density) { 8.dp.toPx() }
        val padExpandedPx = with(density) { 10.dp.toPx() }
        val titleSlideMaxPx = with(density) { 14.dp.toPx() }
        val controlsSlideMaxPx = with(density) { 8.dp.toPx() }
        val overFollowPx = with(density) { 120.dp.toPx() }

        // 1. 展开态背景触控层（置于内容层之下，使右侧 4 枚播控钮正常命中，其余区域点击进播放大屏、右滑收起）
        if (expanded) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .fillMaxWidth()
                    .height(capsuleHeightDp)
                    .semantics { contentDescription = song?.title ?: "未在播放" }
                    .pointerInput(swipeCollapseThresholdPx) {
                        var dxSum = 0f
                        detectHorizontalDragGestures(
                            onDragStart = { dxSum = 0f },
                            onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                            onDragEnd = { if (dxSum > swipeCollapseThresholdPx) onToggleExpanded() },
                        )
                    }
                    .clickable(
                        interactionSource = capsuleInteraction,
                        indication = null,
                        onClick = onOpenNowPlaying,
                    ),
            )
        }

        // 2. 固定全宽内容层（恒定挂载不销毁，所有位移/透明/圆角/缩放均由 GPU graphicsLayer 独立完成）
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(capsuleHeightDp),
        ) {
            // 2a. 歌曲标题与副标：定锚于中腹安全区，展开渐入轻滑、收起提前溶隐（绝不被圆角裁切）
            Column(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .fillMaxWidth()
                    .padding(start = 60.dp, end = 140.dp)
                    .graphicsLayer {
                        val raw = leadState.value
                        val p = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val a = if (expanded) smoothStep(0.32f, 0.86f, p) else smoothStep(0.54f, 0.95f, p)
                        alpha = a
                        translationX = (1f - a) * titleSlideMaxPx - over * overFollowPx
                    },
            ) {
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

            // 2b. 右侧播控按钮组：原地定锚右侧，展开时待空间到位优雅浮现、收起时先温和淡缩退场（彻底告别按钮被胶囊右缘腰斩）
            Row(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .fillMaxHeight()
                    .padding(end = 6.dp)
                    .graphicsLayer {
                        val p = leadState.value.coerceIn(0f, 1f)
                        val a = if (expanded) smoothStep(0.38f, 0.90f, p) else smoothStep(0.56f, 0.95f, p)
                        alpha = a
                        val s = 0.88f + 0.12f * a
                        scaleX = s
                        scaleY = s
                        translationX = (1f - a) * controlsSlideMaxPx
                    },
                verticalAlignment = Alignment.CenterVertically,
            ) {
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

            // 2c. 共享专辑封面：锁死胶囊前沿流淌位移，圆-方连续形变与黑胶旋转全在 GPU graphicsLayer 内完成
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .size(40.dp)
                    .graphicsLayer {
                        val raw = leadState.value
                        val p = raw.coerceIn(0f, 1f)
                        val over = (raw - 1f).coerceIn(0f, 0.05f)
                        val ps = pressScaleState.value
                        val pillW = capsulePx + (fullWidthPx - capsulePx) * p
                        val pillLeft = fullWidthPx - pillW
                        val startPad = padCollapsedPx + (padExpandedPx - padCollapsedPx) * p
                        translationX = pillLeft + startPad - over * overFollowPx
                        scaleX = ps
                        scaleY = ps
                    },
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            val p = leadState.value.coerceIn(0f, 1f)
                            rotationZ = vinylAngleState.floatValue
                            clip = true
                            shape = RoundedCornerShape(20.dp - 10.dp * p)
                        }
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
                        Box(
                            modifier = Modifier
                                .size(8.dp)
                                .graphicsLayer {
                                    val p = leadState.value.coerceIn(0f, 1f)
                                    alpha = (1f - p * 3.2f).coerceIn(0f, 1f)
                                }
                                .clip(CircleShape)
                                .background(if (isLight) Color(0xE6F7F8FC) else Color(0xD812141B)),
                        )
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = if (expanded) spec.mutedInk else spec.foregroundInk,
                            size = 19.dp,
                        )
                    }
                }

                if (isPlaying && song != null) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .offset(x = 2.dp, y = (-2).dp)
                            .graphicsLayer {
                                val p = leadState.value.coerceIn(0f, 1f)
                                alpha = (1f - p * 3.2f).coerceIn(0f, 1f)
                            }
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(Color(0xFFFA2D48)),
                    )
                }
            }
        }

        // 3. 收起态水珠顶层触控区（置于内容层之上，确保 56dp 水珠点击与左滑 100% 命中展开，同时左侧完全透传）
        if (!expanded) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterEnd)
                    .size(capsuleHeightDp)
                    .semantics { contentDescription = "展开播放胶囊" }
                    .pointerInput(swipeExpandThresholdPx) {
                        var dxSum = 0f
                        detectHorizontalDragGestures(
                            onDragStart = { dxSum = 0f },
                            onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                            onDragEnd = { if (dxSum < -swipeExpandThresholdPx) onToggleExpanded() },
                        )
                    }
                    .clickable(
                        interactionSource = capsuleInteraction,
                        indication = null,
                        onClick = onToggleExpanded,
                    ),
            )
        }
    }
}
