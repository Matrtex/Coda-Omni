// Android 悬浮液态玻璃黏性水珠可展开/收起播放胶囊：收起为右侧 58dp 旋转黑胶液滴球，点击或滑动沿 AGSL Metaball SDF 黏性拉丝展开为完整播放条。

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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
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
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/** OriginOS 7 / iOS 26 实时背景折射 Metaball 黏性水珠播放胶囊着色器（深浅双模式统一光学基准，零白边、零黑边）。 */
private const val MINI_PLAYER_VISCOUS_AGSL = """
uniform shader uInput;
uniform float2 uSize;
uniform float2 uAnchorCenter;
uniform float uAnchorR;
uniform float2 uBodyCenter;
uniform float2 uBodyHalf;
uniform float uBodyR;
uniform float uSmooth;
uniform float uExpand;
uniform float uIsLight;
uniform float uTintAlpha;
uniform float uSaturation;
uniform float uPxPerDp;
uniform float uBevelPx;
uniform float uRefractPx;
uniform float uDispersionPx;
uniform float uPressGlow;

float smin(float a, float b, float k) {
    if (k <= 0.05) return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float roundBoxSdf(float2 p, float2 b, float r) {
    float2 q = abs(p) - max(b - float2(r), float2(0.0));
    return length(max(q, float2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

float sceneSdf(float2 p) {
    float d0 = length(p - uAnchorCenter) - uAnchorR;
    if (uBodyHalf.x > 0.5 && uBodyHalf.y > 0.5) {
        float d1 = roundBoxSdf(p - uBodyCenter, uBodyHalf, uBodyR);
        return smin(d0, d1, uSmooth);
    }
    return d0;
}

half4 main(float2 fragCoord) {
    float d = sceneSdf(fragCoord);
    float bodyAlpha = smoothstep(1.15, -1.05, d);
    if (bodyAlpha <= 0.002) {
        return half4(0.0);
    }

    float eps = 1.15;
    float gx = sceneSdf(fragCoord + float2(eps, 0.0)) - sceneSdf(fragCoord - float2(eps, 0.0));
    float gy = sceneSdf(fragCoord + float2(0.0, eps)) - sceneSdf(fragCoord - float2(0.0, eps));
    float2 g = float2(gx, gy);
    float gLen = length(g);
    float2 n = (gLen > 0.0001) ? (g / gLen) : float2(0.0, -1.0);

    float edgeDistPx = max(-d, 0.0);
    float inset = clamp(edgeDistPx / max(uBevelPx, 1.0), 0.0, 1.0);
    float bevelSlope = pow(1.0 - inset, 2.8);
    float2 samplePos = fragCoord - n * (bevelSlope * uRefractPx);
    float2 disp = n * (bevelSlope * uDispersionPx);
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
        float rimShade = smoothstep(1.4 * uPxPerDp, 0.0, edgeDistPx) * 0.05;
        rgb -= float3(rimShade);
    } else {
        float adaptiveShade = clamp(uTintAlpha + 0.24 * smoothstep(0.32, 0.88, luma), 0.16, 0.46);
        rgb = mix(rgb, float3(0.050, 0.055, 0.070), adaptiveShade);
        rgb += float3(0.018, 0.022, 0.030) * (1.0 - bevelSlope * 0.5);
    }

    float crispRim = smoothstep(1.35 * uPxPerDp, 0.45 * uPxPerDp, edgeDistPx) * smoothstep(0.0, 0.35 * uPxPerDp, edgeDistPx);
    float2 lightDir = normalize(float2(-0.74, -0.67));
    float specularMask = 0.12 + pow(max(dot(n, lightDir), 0.0), 5.0) * 0.88 + pow(max(dot(n, -lightDir), 0.0), 6.0) * 0.48;
    float3 envLight = mix(float3(0.92, 0.95, 1.0), clamp(rgb * 1.45 + 0.22, 0.0, 1.0), 0.55);
    float rimPower = (uIsLight > 0.5) ? 0.36 : 0.22;
    rgb += envLight * (crispRim * specularMask * rimPower);

    float tensionGlow = sin(clamp(uExpand, 0.0, 1.0) * 3.14159) * bevelSlope * 0.055;
    float pressBoost = uPressGlow * (1.0 - bevelSlope * 0.5) * ((uIsLight > 0.5) ? 0.16 : 0.13);
    rgb = clamp(rgb + float3(tensionGlow + pressBoost), 0.0, 1.0);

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

    val orbInteraction = remember { MutableInteractionSource() }
    val orbPressed by orbInteraction.collectIsPressedAsState()
    val pressGlow by animateFloatAsState(
        targetValue = if (orbPressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        label = "miniOrbGlow",
    )
    val orbScale by animateFloatAsState(
        targetValue = if (orbPressed && !expanded) 1.07f else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 420f),
        label = "miniOrbScale",
    )

    // 双相弹性弹簧：与正在播放页 LiquidViscousActionDock 同款拉丝水珠张力节拍
    val leadProgress by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.68f, stiffness = 245f),
        label = "miniViscousLead",
    )
    val bodyProgress by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.63f, stiffness = 195f),
        label = "miniViscousBody",
    )

    val p1 = leadProgress.coerceIn(0f, 1.08f)
    val p2 = bodyProgress.coerceIn(0f, 1.08f)
    val clampedP1 = p1.coerceIn(0f, 1f)
    val clampedP2 = p2.coerceIn(0f, 1f)
    val pullTension = sin((clampedP1 * PI).toFloat()).coerceAtLeast(0f)

    // 收起态水珠内旋转唱片角度（仅在播且收起态转动，省电零空转）
    val spinTransition = rememberInfiniteTransition(label = "miniVinylSpin")
    val vinylAngle by spinTransition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(14_000, easing = LinearEasing), RepeatMode.Restart),
        label = "miniVinylAngle",
    )
    var frozenVinylAngle by remember { mutableFloatStateOf(0f) }
    val activeVinylAngle = if (isPlaying && song != null && clampedP1 < 0.75f) {
        frozenVinylAngle = vinylAngle
        vinylAngle
    } else {
        frozenVinylAngle
    }

    val barHeightDp = 60.dp
    val orbSizeDp = 58.dp
    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) rememberGraphicsLayer() else null
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) rememberGraphicsLayer() else null
    val viscousShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(MINI_PLAYER_VISCOUS_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    val swipeCollapseThresholdPx = with(density) { 42.dp.toPx() }
    val swipeExpandThresholdPx = with(density) { 24.dp.toPx() }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(barHeightDp)
            .onGloballyPositioned { coords -> myOriginInRoot = coords.positionInRoot() }
            .drawBehind {
                val w = size.width
                val h = size.height
                if (w < 2f || h < 2f) return@drawBehind

                val orbR = (orbSizeDp.toPx() * 0.5f).coerceAtMost(h * 0.5f)
                val anchorCx = w - orbR
                val cy = h * 0.5f
                val anchorR = orbR * orbScale * (1f - 0.045f * pullTension)

                // 展开体从右侧水珠拉丝分离并向左延展为整条 60dp 胶囊；完全收起时尺寸与融合系数归零防膨胀
                val showBody = clampedP2 > 0.015f
                val bodyHalfH = if (showBody) (orbR * (0.78f + 0.22f * clampedP2)).coerceAtMost(h * 0.5f) else 0f
                val bodyTargetLeft = 0f
                val bodyCurrentLeft = (anchorCx - orbR) * (1f - p2) + bodyTargetLeft * p2
                val bodyCurrentRight = w
                val bodyHalfW = if (showBody) ((bodyCurrentRight - bodyCurrentLeft) * 0.5f).coerceAtLeast(bodyHalfH) else 0f
                val bodyCx = bodyCurrentRight - bodyHalfW
                val smoothK = if (showBody) (28.dp.toPx() * pullTension) else 0f

                if (
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
                    backdrop != null &&
                    blurLayer != null &&
                    lensLayer != null &&
                    viscousShader != null &&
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

                    viscousShader.setFloatUniform("uSize", w, h)
                    viscousShader.setFloatUniform("uAnchorCenter", anchorCx, cy)
                    viscousShader.setFloatUniform("uAnchorR", anchorR)
                    viscousShader.setFloatUniform("uBodyCenter", bodyCx, cy)
                    viscousShader.setFloatUniform("uBodyHalf", bodyHalfW, bodyHalfH)
                    viscousShader.setFloatUniform("uBodyR", bodyHalfH)
                    viscousShader.setFloatUniform("uSmooth", smoothK)
                    viscousShader.setFloatUniform("uExpand", clampedP1)
                    viscousShader.setFloatUniform("uIsLight", if (isLight) 1f else 0f)
                    viscousShader.setFloatUniform("uTintAlpha", if (isLight) 0.26f else 0.24f)
                    viscousShader.setFloatUniform("uSaturation", if (isLight) 1.32f else 1.38f)
                    viscousShader.setFloatUniform("uPxPerDp", this.density)
                    viscousShader.setFloatUniform("uBevelPx", 7.5.dp.toPx())
                    viscousShader.setFloatUniform("uRefractPx", 6.5.dp.toPx())
                    viscousShader.setFloatUniform("uDispersionPx", 0.75.dp.toPx())
                    viscousShader.setFloatUniform("uPressGlow", pressGlow)

                    lensLayer.renderEffect = RenderEffect.createRuntimeShaderEffect(
                        viscousShader,
                        "uInput",
                    ).asComposeRenderEffect()
                    lensLayer.record(size = IntSize(w.roundToInt(), h.roundToInt())) {
                        translate(left = -bleedPx.toFloat(), top = -bleedPx.toFloat()) {
                            drawLayer(blurLayer)
                        }
                    }
                    drawLayer(lensLayer)
                } else {
                    drawFallbackViscousMiniBar(
                        spec = spec,
                        anchorCx = anchorCx,
                        cy = cy,
                        anchorR = anchorR,
                        bodyCx = bodyCx,
                        bodyHalfW = bodyHalfW,
                        bodyHalfH = bodyHalfH,
                        showBody = showBody,
                        tension = pullTension,
                    )
                }
            },
        contentAlignment = Alignment.CenterEnd,
    ) {
        // 展开态完整悬浮播放胶囊内容（仅在展开或过渡中渲染，完全收起后左侧区域 100% 透传点击不遮挡页面）
        if (clampedP2 > 0.14f) {
            val contentAlpha = ((clampedP2 - 0.18f) / 0.82f).coerceIn(0f, 1f)
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        alpha = contentAlpha
                        translationX = (1f - clampedP2) * with(density) { 26.dp.toPx() }
                    }
                    .then(
                        if (expanded) {
                            Modifier
                                .pointerInput(swipeCollapseThresholdPx) {
                                    var dxSum = 0f
                                    detectHorizontalDragGestures(
                                        onDragStart = { dxSum = 0f },
                                        onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                                        onDragEnd = { if (dxSum > swipeCollapseThresholdPx) onToggleExpanded() },
                                    )
                                }
                                .clickable(
                                    interactionSource = remember { MutableInteractionSource() },
                                    indication = null,
                                    onClick = onOpenNowPlaying,
                                )
                        } else {
                            Modifier
                        },
                    )
                    .padding(start = 10.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(IosSquircleShape(10.dp))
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
                    } else {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.MusicNote,
                            tint = spec.mutedInk,
                            size = 18.dp,
                        )
                    }
                }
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

        // 收起态右侧 58dp 悬浮水珠球（1:1 垂直对齐底栏右侧搜索球，支持轻点或左滑黏性拉丝展开）
        if (clampedP1 < 0.82f) {
            val orbAlpha = ((0.78f - clampedP1) / 0.78f).coerceIn(0f, 1f)
            Box(
                modifier = Modifier
                    .size(orbSizeDp)
                    .graphicsLayer {
                        alpha = orbAlpha
                        scaleX = orbScale * (0.86f + 0.14f * orbAlpha)
                        scaleY = orbScale * (0.86f + 0.14f * orbAlpha)
                    }
                    .clip(CircleShape)
                    .semantics { contentDescription = "展开播放胶囊" }
                    .then(
                        if (!expanded) {
                            Modifier
                                .pointerInput(swipeExpandThresholdPx) {
                                    var dxSum = 0f
                                    detectHorizontalDragGestures(
                                        onDragStart = { dxSum = 0f },
                                        onHorizontalDrag = { _, dragAmount -> dxSum += dragAmount },
                                        onDragEnd = { if (dxSum < -swipeExpandThresholdPx) onToggleExpanded() },
                                    )
                                }
                                .clickable(
                                    interactionSource = orbInteraction,
                                    indication = null,
                                    onClick = onToggleExpanded,
                                )
                        } else {
                            Modifier
                        },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                if (artwork != null && song != null) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .graphicsLayer { rotationZ = activeVinylAngle }
                            .clip(CircleShape)
                            .background(if (isLight) Color(0xFFEAEBF0) else Color(0xFF1A1B20)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Image(
                            bitmap = artwork,
                            contentDescription = song.title,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                        Box(
                            modifier = Modifier
                                .size(9.dp)
                                .clip(CircleShape)
                                .background(if (isLight) Color(0xE6F7F8FC) else Color(0xD812141B)),
                        )
                    }
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.MusicNote,
                        tint = spec.foregroundInk,
                        size = 20.dp,
                    )
                }

                if (isPlaying && song != null) {
                    Box(
                        modifier = Modifier
                            .align(Alignment.TopEnd)
                            .padding(top = 8.dp, end = 8.dp)
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(Color(0xFFFA2D48)),
                    )
                }
            }
        }
    }
}

private fun DrawScope.drawFallbackViscousMiniBar(
    spec: LiquidGlassSpec,
    anchorCx: Float,
    cy: Float,
    anchorR: Float,
    bodyCx: Float,
    bodyHalfW: Float,
    bodyHalfH: Float,
    showBody: Boolean,
    tension: Float,
) {
    val fillBrush = Brush.verticalGradient(listOf(spec.fallbackFillTop, spec.fallbackFillBottom))
    if (showBody) {
        val left = bodyCx - bodyHalfW
        val top = cy - bodyHalfH
        drawRoundRect(
            brush = fillBrush,
            topLeft = Offset(left, top),
            size = Size(bodyHalfW * 2f, bodyHalfH * 2f),
            cornerRadius = CornerRadius(bodyHalfH, bodyHalfH),
        )
        val bodyLeftEdge = left + bodyHalfH
        val dist = abs(anchorCx - bodyLeftEdge)
        if (tension > 0.05f && dist > 2f && dist < anchorR * 2.4f) {
            val neck = (anchorR * 0.42f * tension).coerceAtLeast(2f)
            val midX = (anchorCx + bodyLeftEdge) * 0.5f
            val angle = (PI / 4.2).toFloat()
            val bridge = Path().apply {
                moveTo(bodyLeftEdge + bodyHalfH * cos(angle), cy - bodyHalfH * sin(angle))
                quadraticTo(midX, cy - neck, anchorCx - anchorR * cos(angle), cy - anchorR * sin(angle))
                lineTo(anchorCx - anchorR * cos(angle), cy + anchorR * sin(angle))
                quadraticTo(midX, cy + neck, bodyLeftEdge + bodyHalfH * cos(angle), cy + bodyHalfH * sin(angle))
                close()
            }
            drawPath(bridge, brush = fillBrush)
        }
    }
    drawCircle(brush = fillBrush, radius = anchorR, center = Offset(anchorCx, cy))
}
