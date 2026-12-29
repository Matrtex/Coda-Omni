// 黑胶保持静止，只旋转封套。两面共享轴心与投影，侧边交接不依赖播放时间。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.*
import kotlin.math.*

internal val MatteSleeveLightBg = Color(0xFFF4F5F8)
internal val MatteSleeveDarkBg = Color(0xFF16171C)
internal val MatteSleeveLightBorder = Color(0x16141518)
internal val MatteSleeveDarkBorder = Color(0x18FFFFFF)
internal val SleeveCornerRadius = 10.dp

internal fun matteSleeveBackground(isLight: Boolean): Color =
    if (isLight) MatteSleeveLightBg else MatteSleeveDarkBg

internal fun matteSleeveBorder(isLight: Boolean): Color =
    if (isLight) MatteSleeveLightBorder else MatteSleeveDarkBorder

internal fun sleeveAngle(q: Float) = 180f * q.coerceIn(-.015f, 1.015f)
internal fun sleeveSide(q: Float, width: Float): Int {
    val angle = sleeveAngle(q)
    return when {
        angle == 90f || width * abs(cos(angle * PI / 180)) < 1 -> 0
        angle < 90f -> -1
        else -> 1
    }
}
private fun lift(q: Float) = sin(PI * q.coerceIn(0f, 1f)).toFloat().let { it * it }

@Composable
internal fun RecordSleeve(art: ImageBitmap, side: Dp, spec: LiquidGlassSpec, turn: SleeveTurn) {
    val shape = remember { IosSquircleShape(SleeveCornerRadius) }
    val effects = LocalRenderEffects.current
    val reduced = turn.reduced
    val phase = turn.phase
    Box(Modifier.size(side)) {
        if (effects && !reduced) Canvas(Modifier.matchParentSize().drawWithCache {
            val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
            onDrawBehind {
                val q = phase.value
                val u = lift(q)
                if (u < .001f) return@onDrawBehind
                val half = center.x * abs(cos(sleeveAngle(q) * PI / 180)).toFloat()
                val offset = (4 + 4 * u).dp.toPx()
                paint.setShadowLayer((8 + 6 * u).dp.toPx(), 0f, offset, Color.Black.copy(.08f * u).toArgb())
                paint.color = Color.Black.copy(.08f * u).toArgb()
                drawContext.canvas.nativeCanvas.drawRoundRect(center.x - half, 0f, center.x + half, size.height,
                    SleeveCornerRadius.toPx(), SleeveCornerRadius.toPx(), paint)
            }
        }) {}
        for (back in listOf(false, true)) {
            Box(Modifier.matchParentSize().graphicsLayer {
                val q = phase.value
                val face = sleeveSide(q, size.width)
                alpha = if (reduced) {
                    if (back) q.coerceIn(0f, 1f) else 1f
                } else if (face == (if (back) 1 else -1)) 1f else 0f
                val u = if (reduced) 0f else lift(q)
                cameraDistance = maxOf(1f, size.width * 6f)
                transformOrigin = TransformOrigin.Center
                rotationY = if (reduced) 0f else sleeveAngle(q) - (if (back) 180f else 0f)
                scaleX = 1 + .018f * u
                scaleY = scaleX
                translationY = -4.dp.toPx() * u
                shadowElevation = if (reduced && back || alpha == 0f) 0f else (5 + 7 * u).dp.toPx()
                this.shape = shape
                clip = true
            }.drawWithContent {
                drawContent()
                if (!effects || reduced) return@drawWithContent
                val p = phase.value.coerceIn(0f, 1f)
                val u = lift(p)
                if (u < .001f) return@drawWithContent
                val x = size.width * (-.12f + 1.24f * p)
                val half = .11f * size.width
                val highlight = Color.White.copy((if (spec.isLight) .1f else .06f) * u)
                rotate(12f, Offset(x, center.y)) {
                    drawRect(Brush.horizontalGradient(listOf(Color.Transparent, highlight, Color.Transparent), x-half, x+half),
                        Offset(x-half, -center.y), androidx.compose.ui.geometry.Size(half*2, size.height*2))
                }
            }) {
                if (!back) Image(art, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else Box(Modifier.fillMaxSize()
                    .background(matteSleeveBackground(spec.isLight))
                    .border(.75.dp, matteSleeveBorder(spec.isLight), shape)
                    .padding(horizontal = if (side < 292.dp) 14.dp else 18.dp)) {
                    RecordIndex(spec, turn, false, compact = side < 292.dp)
                }
            }
        }
        if (!reduced) Canvas(Modifier.matchParentSize()) {
            if (sleeveSide(phase.value, size.width) == 0)
                drawLine(spec.indexMuted, Offset(center.x, 0f), Offset(center.x, size.height), 1f)
        }
    }
}
