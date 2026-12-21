// Android 1:1 极清液态玻璃光学引擎：API 33+ 原生 AGSL 微边菲涅尔着色器与全版本极清胶囊底栏。

package dev.codaomni.android.ui.components

import android.graphics.RuntimeShader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// Android 13+ (API 33+) 水感极清通透 AGSL 液态玻璃着色器（极低着墨 + 边缘菲涅尔水膜折射 + 微色散焦散高光）
private const val LIQUID_GLASS_AGSL_SHADER = """
    uniform float2 uSize;
    uniform float uRadius;
    uniform float uTintAlpha;

    float sdRoundRect(float2 p, float2 b, float r) {
        float2 q = abs(p) - b + r;
        return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
    }

    half4 main(float2 fragCoord) {
        float2 halfSize = uSize * 0.5;
        float2 p = fragCoord - halfSize;
        float r = min(uRadius, min(halfSize.x, halfSize.y));
        float d = sdRoundRect(p, halfSize, r);
        if (d > 0.5) {
            return half4(0.0);
        }

        float2 uv = fragCoord / max(uSize, float2(1.0));
        float edgeDist = clamp(-d / max(min(halfSize.x, halfSize.y) * 0.28, 1.0), 0.0, 1.0);
        float rim = pow(1.0 - edgeDist, 3.2);

        float diag = clamp(1.0 - (uv.x * 0.62 + uv.y * 0.78), 0.0, 1.0);
        float echo = clamp((uv.x * 0.62 + uv.y * 0.78) - 0.52, 0.0, 1.0);
        float meniscus = pow(1.0 - uv.y, 4.0) * 0.08;
        float3 prism = float3(0.96 + 0.06 * diag, 0.98, 1.0 + 0.07 * echo);
        float spec = pow(diag, 1.9) * 0.36 + pow(echo, 2.0) * 0.20;

        float3 baseCol = float3(0.09, 0.11, 0.15) + float3(meniscus) + rim * prism * spec;
        float alpha = clamp(uTintAlpha * 0.72 + rim * 0.24 + meniscus * 0.3, 0.0, 0.72);
        return half4(baseCol * alpha, alpha);
    }
"""

/** 平衡态薄边通透液态玻璃修饰符（自然通透玻璃底面 + 135° 轻柔微光 + 1dp 极细方向性菲涅尔微边）。 */
fun Modifier.iosLiquidGlass(
    cornerRadius: Dp = 99.dp,
    tintAlpha: Float = 0.34f,
    elevation: Dp = 10.dp,
): Modifier = composed {
    val shape = RoundedCornerShape(cornerRadius)
    val agslShader = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_GLASS_AGSL_SHADER) }.getOrNull()
        } else {
            null
        }
    }

    this
        .shadow(elevation = elevation, shape = shape, clip = false, ambientColor = Color.Black.copy(alpha = 0.4f), spotColor = Color.Black.copy(alpha = 0.4f))
        .clip(shape)
        .drawBehind {
            val radiusPx = minOf(cornerRadius.toPx(), minOf(size.width, size.height) / 2f)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && agslShader != null) {
                agslShader.setFloatUniform("uSize", size.width, size.height)
                agslShader.setFloatUniform("uRadius", radiusPx)
                agslShader.setFloatUniform("uTintAlpha", tintAlpha)
                drawRect(brush = ShaderBrush(agslShader))
            } else {
                drawRoundRect(
                    color = Color(0xFF161820).copy(alpha = tintAlpha),
                    cornerRadius = CornerRadius(radiusPx, radiusPx),
                )
                drawRoundRect(
                    brush = Brush.linearGradient(
                        colors = listOf(
                            Color.White.copy(alpha = 0.07f),
                            Color.White.copy(alpha = 0.01f),
                            Color.Black.copy(alpha = 0.06f),
                        ),
                        start = Offset.Zero,
                        end = Offset(size.width, size.height),
                    ),
                    cornerRadius = CornerRadius(radiusPx, radiusPx),
                )
            }

            // 1dp 极细方向性菲涅尔微边（0.28 -> 0.04 -> 0.14）
            drawRoundRect(
                brush = Brush.linearGradient(
                    colors = listOf(
                        Color.White.copy(alpha = 0.28f),
                        Color.White.copy(alpha = 0.04f),
                        Color.White.copy(alpha = 0.14f),
                    ),
                    start = Offset.Zero,
                    end = Offset(size.width, size.height),
                ),
                cornerRadius = CornerRadius(radiusPx, radiusPx),
                style = Stroke(width = 1.dp.toPx()),
            )
        }
}

/** 带弹簧膨大反馈的 1:1 极清圆形悬浮玻璃控制球（仅用于顶栏工具与独立搜索球）。 */
@Composable
fun LiquidGlassOrbButton(
    size: Dp,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 1.05f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        label = "orbScale",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer(scaleX = scale, scaleY = scale)
            .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.5f, elevation = 8.dp)
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

data class LiquidDockItem(val id: String, val label: String, val icon: ImageVector)

/** 1:1 iOS 26 分离式极清液态玻璃底部导航栏（左侧主胶囊透镜 + 右侧独立圆形搜索球）。 */
@Composable
fun LiquidGlassFloatingDock(
    items: List<LiquidDockItem>,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .height(58.dp)
                .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.56f, elevation = 12.dp)
                .padding(horizontal = 6.dp, vertical = 5.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items.forEach { tab ->
                val selected = activeTab == tab.id
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(99.dp))
                        .background(if (selected) Color.White.copy(alpha = 0.13f) else Color.Transparent)
                        .then(
                            if (selected) {
                                Modifier.border(0.75.dp, Color.White.copy(alpha = 0.22f), RoundedCornerShape(99.dp))
                            } else {
                                Modifier
                            },
                        )
                        .clickable { onSelectTab(tab.id) }
                        .padding(vertical = 5.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Icon(
                        imageVector = tab.icon,
                        contentDescription = tab.label,
                        tint = if (selected) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.68f),
                        modifier = Modifier.size(20.dp),
                    )
                    Text(
                        text = tab.label,
                        color = if (selected) Color(0xFFFA2D48) else Color.White.copy(alpha = 0.68f),
                        fontSize = 10.sp,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    )
                }
            }
        }

        LiquidGlassOrbButton(
            size = 58.dp,
            onClick = { onSelectTab("search") },
        ) {
            Icon(
                imageVector = Icons.Rounded.Search,
                contentDescription = "搜索",
                tint = if (activeTab == "search") Color(0xFFFA2D48) else Color.White.copy(alpha = 0.92f),
                modifier = Modifier.size(22.dp),
            )
        }
    }
}
