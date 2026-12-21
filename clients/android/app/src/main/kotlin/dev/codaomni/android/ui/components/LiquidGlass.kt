// Android 1:1 极清液态玻璃光学引擎：深浅双套唯一 LiquidGlassSpec 基准、API 33+ 原生 AGSL 着色器与极清胶囊底栏。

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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** 全应用唯一液态玻璃深浅双套光学参数基准（严禁各页面维护独立玻璃色值常量）。 */
@Immutable
data class LiquidGlassSpec(
    val isLight: Boolean,
    val pageCanvas: Color,
    val fallbackFillTop: Color,
    val fallbackFillBottom: Color,
    val sheenTop: Color,
    val sheenMid: Color,
    val sheenBottom: Color,
    val borderTop: Color,
    val borderMid: Color,
    val borderBottom: Color,
    val borderWidth: Dp,
    val shadowColor: Color,
    val foregroundInk: Color,
    val secondaryInk: Color,
    val mutedInk: Color,
    val activeAccent: Color,
    val activePillBg: Color,
    val activePillBorder: Color,
    val surfaceCardBg: Color,
    val surfaceBorder: Color,
    val dividerColor: Color,
    val primaryCtaBg: Color,
    val primaryCtaFg: Color,
    val secondaryCtaBg: Color,
    val secondaryCtaFg: Color,
    val inputBg: Color,
    val inputBorder: Color,
    val inputFocusBorder: Color,
    val trackBg: Color,
    val trackFill: Color,
) {
    companion object {
        /** 深色模式唯一参数：纯净黑曜石画布 #0B0B0D、烟熏黑曜石玻璃、极隐暗晶细边 #15FFFFFF、纯白高亮 #F2F3F6。 */
        val Dark = LiquidGlassSpec(
            isLight = false,
            pageCanvas = Color(0xFF0B0B0D),
            fallbackFillTop = Color(0xFF131317),
            fallbackFillBottom = Color(0xFF0F0F13),
            sheenTop = Color(0x0AFFFFFF),
            sheenMid = Color.Transparent,
            sheenBottom = Color(0x08000000),
            borderTop = Color(0x15FFFFFF),
            borderMid = Color(0x0AFFFFFF),
            borderBottom = Color(0x08FFFFFF),
            borderWidth = 0.75.dp,
            shadowColor = Color.Black.copy(alpha = 0.52f),
            foregroundInk = Color(0xFFF2F3F6),
            secondaryInk = Color(0xA6FFFFFF),
            mutedInk = Color(0x6EFFFFFF),
            activeAccent = Color(0xFFF2F3F6),
            activePillBg = Color(0x1CFFFFFF),
            activePillBorder = Color(0x15FFFFFF),
            surfaceCardBg = Color(0x12FFFFFF),
            surfaceBorder = Color(0x15FFFFFF),
            dividerColor = Color(0x14FFFFFF),
            primaryCtaBg = Color(0xFFF2F3F6),
            primaryCtaFg = Color(0xFF0E0F12),
            secondaryCtaBg = Color(0x18FFFFFF),
            secondaryCtaFg = Color(0xFFF2F3F6),
            inputBg = Color(0x12FFFFFF),
            inputBorder = Color(0x18FFFFFF),
            inputFocusBorder = Color(0x3CFFFFFF),
            trackBg = Color(0x2EFFFFFF),
            trackFill = Color(0xFFF2F3F6),
        )

        /** 浅色模式唯一参数：纯净瓷白画布 #FAFAFB、iOS 26 晶透液态玻璃（零黑边，仅白晶折光与柔空气投影）、曜石墨色 #141518。 */
        val Light = LiquidGlassSpec(
            isLight = true,
            pageCanvas = Color(0xFFFAFAFB),
            fallbackFillTop = Color(0xFAFFFFFF),
            fallbackFillBottom = Color(0xEFF6F8FC),
            sheenTop = Color(0x78FFFFFF),
            sheenMid = Color.Transparent,
            sheenBottom = Color.Transparent,
            borderTop = Color.Transparent,
            borderMid = Color.Transparent,
            borderBottom = Color.Transparent,
            borderWidth = 0.dp,
            shadowColor = Color(0xFF0F172A).copy(alpha = 0.13f),
            foregroundInk = Color(0xFF141518),
            secondaryInk = Color(0x9E1A1B1F),
            mutedInk = Color(0x6E1A1B1F),
            activeAccent = Color(0xFF141518),
            activePillBg = Color(0x12141518),
            activePillBorder = Color.Transparent,
            surfaceCardBg = Color(0xFFF2F3F6),
            surfaceBorder = Color.Transparent,
            dividerColor = Color(0x12141518),
            primaryCtaBg = Color(0xFF141518),
            primaryCtaFg = Color(0xFFFFFFFF),
            secondaryCtaBg = Color(0x10141518),
            secondaryCtaFg = Color(0xFF141518),
            inputBg = Color(0xFFEFF0F4),
            inputBorder = Color.Transparent,
            inputFocusBorder = Color(0x24141518),
            trackBg = Color(0x22141518),
            trackFill = Color(0xFF141518),
        )

        fun of(isLight: Boolean): LiquidGlassSpec = if (isLight) Light else Dark
    }
}

// Android 13+ (API 33+) 极清通透 AGSL 液态玻璃着色器：深色纯中性烟熏黑曜石 float3(0.06, 0.06, 0.075) / 浅色 iOS 26 晶透水晶
private const val LIQUID_GLASS_AGSL_SHADER = """
    uniform float2 uSize;
    uniform float uRadius;
    uniform float uTintAlpha;
    uniform float uIsLight;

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
        float edgeDist = clamp(-d / max(min(halfSize.x, halfSize.y) * 0.30, 1.0), 0.0, 1.0);
        float rim = pow(1.0 - edgeDist, 3.0);
        float topGlow = pow(1.0 - uv.y, 4.0);

        if (uIsLight > 0.5) {
            float3 crystal = float3(1.0, 1.0, 1.0);
            float alpha = clamp(uTintAlpha * 0.78 + rim * 0.12 + topGlow * 0.12, 0.0, 0.90);
            return half4(crystal * alpha, alpha);
        }

        float diag = clamp(1.0 - (uv.x * 0.62 + uv.y * 0.78), 0.0, 1.0);
        float echo = clamp((uv.x * 0.62 + uv.y * 0.78) - 0.52, 0.0, 1.0);
        float meniscus = topGlow * 0.05;
        float3 neutralRim = float3(1.0, 1.0, 1.0);
        float spec = pow(diag, 2.0) * 0.18 + pow(echo, 2.2) * 0.10;

        float3 baseCol = float3(0.06, 0.06, 0.075) + float3(meniscus) + rim * neutralRim * spec;
        float alpha = clamp(uTintAlpha * 0.84 + rim * 0.16 + meniscus * 0.25, 0.0, 0.88);
        return half4(baseCol * alpha, alpha);
    }
"""

/** 统一液态玻璃修饰符：完全由 LiquidGlassSpec.Dark / Light 双套唯一基准驱动。 */
fun Modifier.iosLiquidGlass(
    cornerRadius: Dp = 99.dp,
    tintAlpha: Float = 0.46f,
    elevation: Dp = 10.dp,
    isLight: Boolean = false,
): Modifier = composed {
    val spec = LiquidGlassSpec.of(isLight)
    val shape = IosSquircleShape(cornerRadius)
    val agslShader = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(LIQUID_GLASS_AGSL_SHADER) }.getOrNull()
        } else {
            null
        }
    }

    this
        .shadow(
            elevation = elevation,
            shape = shape,
            clip = false,
            ambientColor = spec.shadowColor,
            spotColor = spec.shadowColor,
        )
        .clip(shape)
        .drawBehind {
            val radiusPx = minOf(cornerRadius.toPx(), minOf(size.width, size.height) / 2f)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && agslShader != null) {
                agslShader.setFloatUniform("uSize", size.width, size.height)
                agslShader.setFloatUniform("uRadius", radiusPx)
                agslShader.setFloatUniform("uTintAlpha", tintAlpha)
                agslShader.setFloatUniform("uIsLight", if (spec.isLight) 1f else 0f)
                drawRect(brush = ShaderBrush(agslShader))
            } else {
                val fillAlpha = if (spec.isLight) (0.76f + tintAlpha * 0.22f).coerceIn(0.76f, 0.96f) else (0.52f + tintAlpha * 0.42f).coerceIn(0.42f, 0.92f)
                drawRoundRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(
                            spec.fallbackFillTop.copy(alpha = fillAlpha),
                            spec.fallbackFillBottom.copy(alpha = fillAlpha),
                        ),
                    ),
                    cornerRadius = CornerRadius(radiusPx, radiusPx),
                )
            }

            // 顶部柔光折光层（浅色仅白晶折光零黑边；深色保持中性暗晶微光）
            drawRoundRect(
                brush = Brush.verticalGradient(
                    colors = listOf(spec.sheenTop, spec.sheenMid, spec.sheenBottom),
                    startY = 0f,
                    endY = if (spec.isLight) size.height * 0.55f else size.height,
                ),
                cornerRadius = CornerRadius(radiusPx, radiusPx),
            )

            // 浅色模式彻底零黑边；深色模式保留极隐暗晶细边 #15FFFFFF
            if (!spec.isLight && spec.borderWidth > 0.dp) {
                drawRoundRect(
                    brush = Brush.verticalGradient(
                        colors = listOf(spec.borderTop, spec.borderMid, spec.borderBottom),
                    ),
                    cornerRadius = CornerRadius(radiusPx, radiusPx),
                    style = Stroke(width = spec.borderWidth.toPx()),
                )
            }
        }
}

/** 带弹簧膨大反馈的 1:1 极清圆形悬浮玻璃控制球（复用统一深浅液态玻璃参数）。 */
@Composable
fun LiquidGlassOrbButton(
    size: Dp,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    isLight: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 1.06f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        label = "orbScale",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer(scaleX = scale, scaleY = scale)
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (isLight) 0.78f else 0.56f,
                elevation = if (isLight) 8.dp else 10.dp,
                isLight = isLight,
            )
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

data class LiquidDockItem(val id: String, val label: String, val icon: CodaIconKind)

/** 1:1 iOS 26 分离式极清液态玻璃底部导航栏（左侧主胶囊透镜 + 右侧独立圆形搜索球）。 */
@Composable
fun LiquidGlassFloatingDock(
    items: List<LiquidDockItem>,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    isLight: Boolean = false,
) {
    val spec = LiquidGlassSpec.of(isLight)
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .height(58.dp)
                .iosLiquidGlass(
                    cornerRadius = 99.dp,
                    tintAlpha = if (isLight) 0.82f else 0.62f,
                    elevation = 12.dp,
                    isLight = isLight,
                )
                .padding(horizontal = 6.dp, vertical = 5.dp),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            items.forEach { tab ->
                val selected = activeTab == tab.id
                val itemInk = if (selected) spec.activeAccent else spec.secondaryInk
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(99.dp))
                        .background(if (selected) spec.activePillBg else Color.Transparent)
                        .then(
                            if (selected && !spec.isLight) {
                                Modifier.border(0.75.dp, spec.activePillBorder, RoundedCornerShape(99.dp))
                            } else {
                                Modifier
                            },
                        )
                        .clickable { onSelectTab(tab.id) }
                        .padding(vertical = 5.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CodaIcon(
                        kind = tab.icon,
                        tint = itemInk,
                        size = 20.dp,
                        active = selected,
                    )
                    Text(
                        text = tab.label,
                        color = itemInk,
                        fontSize = 10.sp,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                    )
                }
            }
        }

        LiquidGlassOrbButton(
            size = 58.dp,
            isLight = isLight,
            onClick = { onSelectTab("search") },
        ) {
            CodaIcon(
                kind = CodaIconKind.Search,
                tint = if (activeTab == "search") spec.activeAccent else spec.secondaryInk,
                size = 21.dp,
                active = activeTab == "search",
            )
        }
    }
}
