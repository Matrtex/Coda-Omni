// 小圆钮和胶囊共用播放栏光学参数，封面只采样底图，避免控件递归录入自身。
package dev.codaomni.android.ui.components

import android.os.Build
import androidx.compose.foundation.background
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
    // 静态页面和省电模式保留亮白通透质感，零灰暗脏底。
    val light = spec.isLight
    if (!live) {
        drawRect((if (light) Color(0xFFFDFDFF) else Color(0xFF14161E)).copy(alpha = if (light) 0.90f else tint.coerceAtLeast(0.68f)))
    }
    val shine = if (light) 0.42f else if (live) 0.14f else 0.19f
    val shade = if (light) Color(0x06000000) else Color(0x0BFFFFFF)
    drawRect(Brush.linearGradient(
        0f to Color.White.copy(alpha = shine),
        0.48f to shade,
        0.78f to Color.White.copy(alpha = shine * 0.35f),
        1f to Color.White.copy(alpha = shine * 0.72f),
    ))
    drawRoundRect(
        brush = Brush.linearGradient(
            0f to Color.White.copy(alpha = if (light) 0.72f else 0.30f),
            0.44f to if (light) Color.Black.copy(alpha = 0.055f) else Color.Transparent,
            1f to Color.White.copy(alpha = if (light) 0.45f else 0.16f),
        ),
        cornerRadius = CornerRadius(size.minDimension / 2),
        style = Stroke(if (live) 0.65.dp.toPx() else 0.85.dp.toPx()),
    )
    if (!live && glow > 0f) drawRect(Color.White.copy(alpha = glow * 0.14f))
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
    val ink = if (accent) spec.platformAccent else spec.foregroundInk
    CompositionLocalProvider(LocalContentColor provides ink) {
        Row(
            modifier.iosTactileClickable(role = Role.Button, onClick = onClick)
                .compactGlass(spec.isLight)
                .background(ink.copy(alpha = if (accent) 0.075f else 0f))
                .padding(contentPadding),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
            content = content,
        )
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
