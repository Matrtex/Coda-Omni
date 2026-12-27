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
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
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
    val motion = LocalMotion.current
    LaunchedEffect(isPlaying, song?.songKey, expanded, motion) {
        if (!motion) return@LaunchedEffect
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

    val containerHeightDp = DockCapsuleEmbed * 2
    val capsuleHeightDp = DockCapsuleHeight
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
                    val blurRadiusPx = LiquidGlassOpticalParams.blurRadiusDp(isLight).toPx()
                    val bleedPx = ceil(blurRadiusPx * 1.6f).toInt().coerceAtLeast(16)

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
                            // 先排除中线以下的内容，避免高斯核把已滚出可见区的封面带回上半部。
                            clipRect(bottom = bleedPx + cy) {
                                translate(left = bleedPx - relX, top = bleedPx - relY) {
                                    drawLayer(backdrop.layer)
                                }
                            }
                        }
                    }

                    val canvas = spec.pageCanvas
                    capsuleShader.setFloatUniform("uDockCanvas", canvas.red, canvas.green, canvas.blue, 1f)
                    capsuleShader.setFloatUniform("uSize", w, h)
                    capsuleShader.setFloatUniform("uPillCenter", pillCx, cy)
                    capsuleShader.setFloatUniform("uPillHalf", pillHalfW, pillHalfH)
                    capsuleShader.setFloatUniform("uPillR", pillHalfH)
                    capsuleShader.setFloatUniform("uExpand", p)
                    capsuleShader.setFloatUniform("uTension", liquidTension)
                    capsuleShader.setFloatUniform("uFlowDir", flowDir)
                    capsuleShader.setFloatUniform("uIsLight", if (isLight) 1f else 0f)
                    capsuleShader.setFloatUniform("uTintAlpha", LiquidGlassOpticalParams.tintAlpha(isLight))
                    capsuleShader.setFloatUniform("uSaturation", LiquidGlassOpticalParams.saturation)
                    capsuleShader.setFloatUniform("uPxPerDp", this.density)
                    capsuleShader.setFloatUniform("uBevelPx", LiquidGlassOpticalParams.bevelDp.toPx())
                    capsuleShader.setFloatUniform("uRefractPx", LiquidGlassOpticalParams.refractDp(isLight).toPx())
                    capsuleShader.setFloatUniform("uDispersionPx", LiquidGlassOpticalParams.dispersionDp.toPx())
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
                    val fillBrush = Brush.verticalGradient(
                        0f to spec.fallbackFillTop,
                        0.5f to spec.fallbackFillBottom.copy(alpha = 0.30f),
                        1f to spec.fallbackFillBottom.copy(alpha = 0.30f),
                        startY = cy - pillHalfH,
                        endY = cy + pillHalfH,
                    )
                    drawRoundRect(
                        brush = fillBrush,
                        topLeft = Offset(pillCx - pillHalfW, cy - pillHalfH),
                        size = Size(pillHalfW * 2f, pillHalfH * 2f),
                        cornerRadius = CornerRadius(pillHalfH, pillHalfH),
                    )
                    if (isLight) {
                        val inset = 0.35.dp.toPx()
                        drawRoundRect(
                            color = Color.Black.copy(alpha = 0.11f),
                            topLeft = Offset(pillCx - pillHalfW + inset, cy - pillHalfH + inset),
                            size = Size((pillHalfW - inset) * 2, (pillHalfH - inset) * 2),
                            cornerRadius = CornerRadius(pillHalfH - inset),
                            style = Stroke(inset * 2),
                        )
                    }
                }
            },
        contentAlignment = Alignment.CenterEnd,
    ) {
        val emptyCompact = song == null && (maxWidth < 340.dp || density.fontScale > 1.45f)
        val buttonSize = ((maxWidth - 120.dp) / 4).coerceIn(36.dp, 48.dp)
        val buttonCount = if (emptyCompact) 2 else 4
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
                    .padding(start = 56.dp, end = buttonSize * buttonCount + 8.dp)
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
                if (density.fontScale <= 1.45f) Text(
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
                if (!emptyCompact) IconButton(onClick = onTogglePlay, enabled = expanded, modifier = Modifier.size(buttonSize)) {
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
                        )
                    }
                }
                if (!emptyCompact) IconButton(onClick = onNext, enabled = expanded, modifier = Modifier.size(buttonSize)) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Forward,
                        contentDescription = "下一首",
                        tint = if (song != null) spec.foregroundInk else spec.mutedInk,
                        size = 19.dp,
                    )
                }
                IconButton(onClick = onOpenQueue, enabled = expanded, modifier = Modifier.size(buttonSize)) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Queue,
                        contentDescription = "播放列表",
                        tint = spec.secondaryInk,
                        size = 17.dp,
                    )
                }
                IconButton(onClick = onToggleExpanded, enabled = expanded, modifier = Modifier.size(buttonSize)) {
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
