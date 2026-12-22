// Android 正在播放页水状黏性液态玻璃横向展开菜单：Android 13+ AGSL 真实 Metaball SDF 拉丝水膜 + 旧版平滑贝塞尔液桥回退。

package dev.codaomni.android.ui.nowplaying

import android.graphics.RuntimeShader
import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.IosSquircleShape
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** AGSL 液态黏性 Metaball 融合着色器：实时计算三液滴平滑最小距离场（smin）、拉丝水膜张力与液态玻璃高光边缘。 */
private const val LIQUID_METABALL_AGSL = """
uniform float2 uSize;
uniform float2 uC0;
uniform float2 uC1;
uniform float2 uC2;
uniform float uR0;
uniform float uR1;
uniform float uR2;
uniform float uSmooth;
uniform float uExpand;

float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / max(k, 0.001);
    return min(a, b) - h * h * k * 0.25;
}

half4 main(float2 fragCoord) {
    float d0 = length(fragCoord - uC0) - uR0;
    float d1 = length(fragCoord - uC1) - uR1;
    float d2 = length(fragCoord - uC2) - uR2;

    float d01 = smin(d0, d1, uSmooth);
    float d = smin(d01, d2, uSmooth);

    float bodyAlpha = smoothstep(1.35, -1.25, d);
    if (bodyAlpha <= 0.002) {
        return half4(0.0);
    }

    // 顶部玻璃弧面高光 + 底部柔暗折射
    float ny = clamp((fragCoord.y - uC0.y) / max(uR0, 1.0), -1.0, 1.0);
    float topSheen = smoothstep(0.35, -1.0, ny) * 0.16;

    // 液滴拉丝桥接处的表面张力流光
    float bridge01 = smoothstep(uSmooth * 0.92, 0.0, abs(d0 - d1)) * smoothstep(2.0, -8.0, d01);
    float bridge12 = smoothstep(uSmooth * 0.92, 0.0, abs(d1 - d2)) * smoothstep(2.0, -8.0, d);
    float tensionGlow = clamp((bridge01 + bridge12) * 0.14 * sin(clamp(uExpand, 0.0, 1.0) * 3.14159), 0.0, 0.18);

    // 液态玻璃轮廓晶边（顶部偏亮，底部柔和）
    float rimBand = smoothstep(2.1, 0.35, abs(d + 0.95));
    float rimIntensity = mix(0.28, 0.10, smoothstep(-0.8, 0.9, ny)) * rimBand;

    float baseAlpha = 0.13 + topSheen * 0.55 + tensionGlow;
    float totalAlpha = clamp((baseAlpha + rimIntensity) * bodyAlpha, 0.0, 0.58);
    float3 glassRgb = float3(0.95, 0.97, 1.0);
    return half4(half3(glassRgb * totalAlpha), half(totalAlpha));
}
"""

/** 右下角水状黏性展开功能球：静息与左侧歌词球严格对称（保证居中输出胶囊 100% 视觉居中），点击后平滑拉丝展开评论与待播队列。 */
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
    val expandProgress by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.66f, stiffness = 250f),
        label = "viscousDockExpand",
    )
    // 第二个液滴略微延迟弹出，营造水滴接力拉伸的黏性张力
    val secondDropletProgress by animateFloatAsState(
        targetValue = if (expanded) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.62f, stiffness = 205f),
        label = "viscousSecondDroplet",
    )

    val p1 = expandProgress.coerceIn(0f, 1.18f)
    val p2 = secondDropletProgress.coerceIn(0f, 1.18f)
    val clampedP1 = p1.coerceIn(0f, 1f)
    val clampedP2 = p2.coerceIn(0f, 1f)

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

    val c1x = anchorCx - stepPx * p1
    val c2x = anchorCx - stepPx * 2f * p2
    // 拉伸瞬间主球略微内收形变，展现液体守恒弹性
    val pullTension = sin((clampedP1 * PI).toFloat()).coerceAtLeast(0f)
    val r0 = orbRadiusPx * (1f - 0.055f * pullTension)
    val r1 = orbRadiusPx * (0.68f + 0.32f * clampedP1)
    val r2 = orbRadiusPx * (0.64f + 0.36f * clampedP2)
    // 中途拉丝期高黏度（32dp），接近完全分离时平滑减张力使水滴自然断开（22dp）
    val smoothK = with(density) { (22f + 12f * pullTension).dp.toPx() }

    val agslShader = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_METABALL_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    Box(
        modifier = modifier
            .width(containerWidthDp)
            .height(containerHeightDp),
    ) {
        // 1. 液态黏性 Metaball 融合基底渲染层
        Canvas(modifier = Modifier.matchParentSize()) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && agslShader != null) {
                agslShader.setFloatUniform("uSize", size.width, size.height)
                agslShader.setFloatUniform("uC0", anchorCx, cy)
                agslShader.setFloatUniform("uC1", c1x, cy)
                agslShader.setFloatUniform("uC2", c2x, cy)
                agslShader.setFloatUniform("uR0", r0)
                agslShader.setFloatUniform("uR1", r1)
                agslShader.setFloatUniform("uR2", r2)
                agslShader.setFloatUniform("uSmooth", smoothK)
                agslShader.setFloatUniform("uExpand", clampedP1)
                drawRect(brush = ShaderBrush(agslShader))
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
        }

        // 2. 展开液滴 A：歌曲评论（带角标）
        if (clampedP2 > 0.08f) {
            val iconScale = (0.55f + 0.45f * clampedP2).coerceIn(0f, 1.08f)
            Box(
                modifier = Modifier
                    .offset {
                        IntOffset(
                            x = (c2x - orbRadiusPx).roundToInt(),
                            y = (cy - orbRadiusPx).roundToInt(),
                        )
                    }
                    .size(orbSizeDp)
                    .graphicsLayer {
                        alpha = ((clampedP2 - 0.12f) / 0.88f).coerceIn(0f, 1f)
                        scaleX = iconScale
                        scaleY = iconScale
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
                Icon(
                    imageVector = Icons.Rounded.ChatBubbleOutline,
                    contentDescription = "歌曲评论",
                    tint = if (commentsActive) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                    modifier = Modifier.size(19.dp),
                )
            }

            if (commentBadge.isNotEmpty() && clampedP2 > 0.45f) {
                val badgeAlpha = ((clampedP2 - 0.45f) / 0.55f).coerceIn(0f, 1f)
                val badgeShape = IosSquircleShape(99.dp)
                Box(
                    modifier = Modifier
                        .offset {
                            IntOffset(
                                x = (c2x + orbRadiusPx * 0.22f).roundToInt(),
                                y = (cy - orbRadiusPx - with(density) { 4.dp.toPx() }).roundToInt(),
                            )
                        }
                        .graphicsLayer { alpha = badgeAlpha }
                        .clip(badgeShape)
                        .background(Color(0xE6181A22))
                        .border(0.65.dp, Color.White.copy(alpha = 0.34f), badgeShape)
                        .padding(horizontal = 4.5.dp, vertical = 1.dp),
                ) {
                    Text(
                        text = commentBadge,
                        color = Color.White,
                        fontSize = 8.5.sp,
                        fontWeight = FontWeight.Bold,
                        lineHeight = 10.sp,
                    )
                }
            }
        }

        // 3. 展开液滴 B：待播队列
        if (clampedP1 > 0.08f) {
            val iconScale = (0.55f + 0.45f * clampedP1).coerceIn(0f, 1.08f)
            Box(
                modifier = Modifier
                    .offset {
                        IntOffset(
                            x = (c1x - orbRadiusPx).roundToInt(),
                            y = (cy - orbRadiusPx).roundToInt(),
                        )
                    }
                    .size(orbSizeDp)
                    .graphicsLayer {
                        alpha = ((clampedP1 - 0.10f) / 0.90f).coerceIn(0f, 1f)
                        scaleX = iconScale
                        scaleY = iconScale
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
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.QueueMusic,
                    contentDescription = "待播队列",
                    tint = if (queueActive) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f),
                    modifier = Modifier.size(20.dp),
                )
            }
        }

        // 4. 最右侧锚点主球：静息显示三点/功能入口（带轻角标提示评论热度），展开平滑旋转形变为关闭叉号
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
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onToggleExpanded,
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (clampedP1 < 0.5f) {
                Icon(
                    imageVector = Icons.Rounded.MoreHoriz,
                    contentDescription = "展开播放功能菜单",
                    tint = Color.White.copy(alpha = 0.88f),
                    modifier = Modifier
                        .size(21.dp)
                        .graphicsLayer {
                            rotationZ = clampedP1 * 90f
                            alpha = (1f - clampedP1 * 2f).coerceIn(0f, 1f)
                        },
                )
            } else {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = "收起播放功能菜单",
                    tint = Color.White.copy(alpha = 0.92f),
                    modifier = Modifier
                        .size(18.dp)
                        .graphicsLayer {
                            rotationZ = (clampedP1 - 1f) * 90f
                            alpha = ((clampedP1 - 0.5f) * 2f).coerceIn(0f, 1f)
                        },
                )
            }
        }
    }
}

/** Android 8–12 回退路径：绘制光滑内凹贝塞尔拉丝液桥与高光玻璃圆珠。 */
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
    val fillColor = Color.White.copy(alpha = 0.14f)
    val rimBrush = Brush.verticalGradient(
        colors = listOf(Color.White.copy(alpha = 0.28f), Color.White.copy(alpha = 0.10f)),
    )

    fun drawBridge(ax: Float, ar: Float, bx: Float, br: Float) {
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
        if (!checkDist || abs(cx - anchorCx) > 2f) {
            drawCircle(color = fillColor, radius = r, center = Offset(cx, cy))
            drawCircle(brush = rimBrush, radius = r - 0.6f, center = Offset(cx, cy), style = Stroke(width = 1.1f))
        }
    }
}
