// 小圆钮和胶囊共用播放栏光学参数，封面只采样底图，避免控件递归录入自身。
package dev.codaomni.android.ui.components

import android.os.Build
import androidx.compose.foundation.layout.*
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp

internal fun Modifier.compactGlass(isLight: Boolean, glow: (() -> Float)? = null) =
    iosLiquidGlass(
        cornerRadius = 99.dp,
        tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight),
        blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight),
        elevation = 3.dp,
        isLight = isLight,
        compactControl = true,
        pressGlowProvider = glow,
    )

internal fun DrawScope.drawControlGlass(spec: LiquidGlassSpec, live: Boolean, tint: Float, glow: Float) {
    // 静态页面和省电模式保留底色透射，用一层斜向柔光表现曲率。
    val light = spec.isLight
    if (!live) drawRect((if (light) Color.White else Color(0xFF10121B)).copy(alpha = tint))
    val shine = if (light) 0.38f else if (live) 0.14f else 0.19f
    val shade = if (light) Color(0x151B2641) else Color(0x0BFFFFFF)
    drawRect(Brush.linearGradient(
        0f to Color.White.copy(alpha = shine),
        0.48f to shade,
        0.78f to Color.White.copy(alpha = shine * 0.32f),
        1f to Color.White.copy(alpha = shine * 0.72f),
    ))
    drawRoundRect(
        brush = Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.32f),
            0.44f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.17f),
        ),
        cornerRadius = CornerRadius(size.minDimension / 2),
        style = Stroke(if (live) 0.6.dp.toPx() else 0.9.dp.toPx()),
    )
    if (!live && glow > 0f) drawRect(Color.White.copy(alpha = glow * 0.12f))
}

@Composable
internal fun GlassAction(
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    accent: Boolean = true,
    contentPadding: PaddingValues = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
    content: @Composable RowScope.() -> Unit,
) {
    val ink = if (accent) spec.primaryCtaFg else spec.foregroundInk
    CompositionLocalProvider(LocalContentColor provides ink) {
        Box(modifier.iosTactileClickable(role = Role.Button, onClick = onClick).sizeIn(minWidth = 48.dp, minHeight = 48.dp),
            contentAlignment = Alignment.Center) {
            Row(
                Modifier.folioFace(if (accent) spec.primaryCtaBg else spec.secondaryCtaBg)
                    .heightIn(min = 36.dp).padding(contentPadding),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
                content = content,
            )
        }
    }
}

@Composable
internal fun GlassCoverBox(
    art: ImageBitmap?,
    modifier: Modifier,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable BoxScope.(Modifier) -> Unit,
) {
    val layer = if (art != null && LocalMotion.current && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S)
        rememberGraphicsLayer() else null
    val host = remember(layer, art) { layer?.let { LiquidGlassBackdropHost(it) } }
    val capture = if (host == null) Modifier else Modifier.onGloballyPositioned {
        host.originInRoot = it.positionInRoot()
        host.sizePx = it.size
    }.drawWithContent {
        host.layer.record { this@drawWithContent.drawContent() }
        drawLayer(host.layer)
    }
    CompositionLocalProvider(LocalLiquidGlassBackdrop provides host) {
        Box(modifier, contentAlignment) { content(capture) }
    }
}
