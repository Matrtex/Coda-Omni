// Android 1:1 极清液态玻璃光学引擎：严格对齐 Windows PC 终版深浅双套唯一 LiquidGlassSpec 基准、实景折射与悬浮底栏。

package dev.codaomni.android.ui.components

import android.graphics.RuntimeShader
import android.os.Build
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** 全应用唯一液态玻璃深浅双套光学参数基准（1:1 对齐 Windows LiquidGlassMaterial.cs）。 */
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
        /** 深色模式唯一参数：黑曜石画布 #0B0B0D、通透液态黑曜水晶、360° 零生硬白边。 */
        val Dark = LiquidGlassSpec(
            isLight = false,
            pageCanvas = Color(0xFF0B0B0D),
            fallbackFillTop = Color(0xCC191B22),
            fallbackFillBottom = Color(0xC4111319),
            sheenTop = Color(0x0BFFFFFF),
            sheenMid = Color.Transparent,
            sheenBottom = Color(0x0A000000),
            borderTop = Color.Transparent,
            borderMid = Color.Transparent,
            borderBottom = Color.Transparent,
            borderWidth = 0.dp,
            shadowColor = Color.Black.copy(alpha = 0.46f),
            foregroundInk = Color(0xFFF5F7FA),
            secondaryInk = Color(0xFFE5E7EB),
            mutedInk = Color(0xFFCDD0D8),
            activeAccent = Color(0xFFF5F7FA),
            activePillBg = Color(0x1EFFFFFF),
            activePillBorder = Color.Transparent,
            surfaceCardBg = Color(0x12FFFFFF),
            surfaceBorder = Color(0x0BFFFFFF),
            dividerColor = Color(0x12FFFFFF),
            primaryCtaBg = Color(0xFFF2F3F6),
            primaryCtaFg = Color(0xFF0E0F12),
            secondaryCtaBg = Color(0x18FFFFFF),
            secondaryCtaFg = Color(0xFFF2F3F6),
            inputBg = Color(0x12FFFFFF),
            inputBorder = Color(0x12FFFFFF),
            inputFocusBorder = Color(0x32FFFFFF),
            trackBg = Color(0x2EFFFFFF),
            trackFill = Color(0xFFF2F3F6),
        )

        /** 浅色模式唯一参数（1:1 同步 Windows LightSpec：瓷白画布 #FAFAFB、中性银白霜雾 #F5F6F9/#ECEDF2、零顶面白带与零黑边）。 */
        val Light = LiquidGlassSpec(
            isLight = true,
            pageCanvas = Color(0xFFFAFAFB),
            fallbackFillTop = Color(0xF5F5F6F9),
            fallbackFillBottom = Color(0xF0ECEDF2),
            sheenTop = Color.Transparent,
            sheenMid = Color.Transparent,
            sheenBottom = Color.Transparent,
            borderTop = Color.Transparent,
            borderMid = Color.Transparent,
            borderBottom = Color.Transparent,
            borderWidth = 0.dp,
            shadowColor = Color.Black.copy(alpha = 0.13f),
            foregroundInk = Color(0xE8141518),
            secondaryInk = Color(0xFF30323A),
            mutedInk = Color(0xFF454852),
            activeAccent = Color(0xFF141518),
            activePillBg = Color(0x14141518),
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

/** 统一液态玻璃修饰符：存在实时取景宿主时执行 OriginOS 7 / iOS 26 深浅双模式全物理凸面折射着色器；独立卡片平滑回落。 */
fun Modifier.iosLiquidGlass(
    cornerRadius: Dp = 99.dp,
    tintAlpha: Float = 0.46f,
    elevation: Dp = 10.dp,
    isLight: Boolean = false,
    pressGlow: Float = 0f,
    pressGlowProvider: (() -> Float)? = null,
): Modifier = composed {
    val spec = LiquidGlassSpec.of(isLight)
    val shape = IosSquircleShape(cornerRadius)
    val backdrop = LocalLiquidGlassBackdrop.current.takeIf { LocalMotion.current }
    var myOriginInRoot by remember { mutableStateOf(Offset.Unspecified) }
    val blurCacheKey = remember { mutableStateOf("") }

    val blurLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        rememberGraphicsLayer()
    } else {
        null
    }
    val lensLayer = if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        rememberGraphicsLayer()
    } else {
        null
    }
    val glassShader = remember(backdrop != null) {
        if (backdrop != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            runCatching { RuntimeShader(ORIGIN_LIQUID_GLASS_AGSL) }.getOrNull()
        } else {
            null
        }
    }

    this
        .then(
            if (backdrop != null) {
                Modifier.onGloballyPositioned { coords ->
                    myOriginInRoot = coords.positionInRoot()
                }
            } else {
                Modifier
            },
        )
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
            val resolvedGlow = pressGlowProvider?.invoke() ?: pressGlow
            val renderedLive = backdrop != null &&
                blurLayer != null &&
                myOriginInRoot != Offset.Unspecified &&
                drawLiveOriginLiquidGlass(
                    backdrop = backdrop,
                    myOriginInRoot = myOriginInRoot,
                    cornerRadiusPx = radiusPx,
                    spec = spec,
                    tintAlpha = tintAlpha,
                    pressGlow = resolvedGlow,
                    blurLayer = blurLayer,
                    lensLayer = lensLayer ?: blurLayer,
                    glassShader = glassShader,
                    blurCacheKey = blurCacheKey,
                )

            if (!renderedLive) {
                if (spec.isLight) {
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(spec.fallbackFillTop, spec.fallbackFillBottom),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                } else {
                    val alphaScale = 0.96f
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            colors = listOf(
                                spec.fallbackFillTop.copy(alpha = alphaScale),
                                spec.fallbackFillBottom.copy(alpha = alphaScale),
                            ),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                    drawRoundRect(
                        brush = Brush.verticalGradient(
                            0.0f to spec.sheenTop,
                            0.45f to spec.sheenMid,
                            1.0f to spec.sheenBottom,
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
                if (resolvedGlow > 0.01f) {
                    drawRoundRect(
                        brush = Brush.radialGradient(
                            colors = listOf(
                                Color.White.copy(alpha = resolvedGlow * (if (spec.isLight) 0.24f else 0.16f)),
                                Color.Transparent,
                            ),
                        ),
                        cornerRadius = CornerRadius(radiusPx, radiusPx),
                    )
                }
            }
        }
}

/** 带弹簧膨大与 OriginOS 7 点触弥散光反馈的圆形悬浮液态玻璃控制球。 */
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
    val scaleState = animateFloatAsState(
        targetValue = if (pressed) 1.07f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.001f,
        label = "orbScale",
    )
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "orbTouchGlow",
    )

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                val s = scaleState.value
                scaleX = s
                scaleY = s
            }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (isLight) 0.45f else 0.36f,
                elevation = if (isLight) 8.dp else 10.dp,
                isLight = isLight,
                pressGlowProvider = { pressGlowState.value },
            )
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
        content = content,
    )
}

data class LiquidDockItem(val id: String, val label: String, val icon: CodaIconKind)

/** 玻璃底板延伸到屏幕边缘，安全区只作用于三个标签和独立搜索触区。 */
@Composable
fun LiquidGlassDock(
    items: List<LiquidDockItem>,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    modifier: Modifier = Modifier,
    isLight: Boolean = false,
    miniPlayer: @Composable () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val sides = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)
    val base = Modifier.fillMaxWidth()
        .iosLiquidGlass(cornerRadius = 0.dp, tintAlpha = 0.86f, elevation = 0.dp, isLight = isLight)
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))
    BoxWithConstraints(modifier.fillMaxWidth()) {
        // 宽屏并排使用同一底板，避免两层控件挤占横屏滚动视口。
        if (maxWidth >= 680.dp && maxWidth > maxHeight) {
            Row(base.padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1.2f)) { miniPlayer() }
                DockActions(items, activeTab, onSelectTab, spec, Modifier.weight(1f))
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Box(Modifier.windowInsetsPadding(sides).padding(horizontal = 12.dp)) { miniPlayer() }
                DockActions(items, activeTab, onSelectTab, spec, base)
            }
        }
    }
}

@Composable
private fun DockActions(
    items: List<LiquidDockItem>,
    activeTab: String,
    onSelectTab: (String) -> Unit,
    spec: LiquidGlassSpec,
    modifier: Modifier,
) {
    Row(
        modifier = modifier.padding(horizontal = 12.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .heightIn(min = 48.dp),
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
                        .clickable { onSelectTab(tab.id) }
                        .heightIn(min = 48.dp)
                        .padding(vertical = 5.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CodaIcon(
                        kind = tab.icon,
                        tint = itemInk,
                        size = 19.dp,
                        active = selected,
                    )
                    Text(
                        text = tab.label,
                        color = itemInk,
                        fontSize = 10.sp,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        Box(
            modifier = Modifier.size(48.dp).clip(RoundedCornerShape(24.dp))
                .background(if (activeTab == "search") spec.activePillBg else spec.secondaryCtaBg)
                .semantics { contentDescription = "搜索" }
                .clickable { onSelectTab("search") },
            contentAlignment = Alignment.Center,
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
