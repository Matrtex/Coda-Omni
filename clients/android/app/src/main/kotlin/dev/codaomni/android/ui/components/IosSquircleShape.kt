// Android Jetpack Compose 统一 Apple iOS G² 连续圆角（Squircle）形状组件：与全端共享精确三次贝塞尔过渡参数。

package dev.codaomni.android.ui.components

import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import kotlin.math.min

/** Apple iOS `.continuous` 连续圆角 Compose Shape 组件，保证 Android 与全端一致的曲率平滑过渡。 */
class IosSquircleShape(private val cornerRadius: Dp) : Shape {
    override fun createOutline(
        size: Size,
        layoutDirection: LayoutDirection,
        density: Density,
    ): Outline {
        val w = size.width
        val h = size.height
        val path = Path()
        if (w <= 0.1f || h <= 0.1f) {
            return Outline.Generic(path)
        }
        val halfMin = min(w, h) * 0.5f
        val r = with(density) { cornerRadius.toPx() }.coerceIn(0f, halfMin)
        if (r >= halfMin - 0.5f) {
            return Outline.Rounded(RoundRect(0f, 0f, w, h, CornerRadius(halfMin, halfMin)))
        }
        if (r <= 0.05f) {
            path.moveTo(0f, 0f)
            path.lineTo(w, 0f)
            path.lineTo(w, h)
            path.lineTo(0f, h)
            path.close()
            return Outline.Generic(path)
        }

        val maxExt = min(r * 1.6f, halfMin)
        val s = ((maxExt / r - 1f) / 0.6f).coerceIn(0f, 1f)
        fun lerp(a: Float, b: Float) = a + (b - a) * s

        val ext = r * lerp(1.0f, 1.6f)
        val c1 = r * lerp(0.82446334f, 1.20766075f)
        val c2x = r * lerp(0.65201921f, 0.88344781f)
        val c2y = r * lerp(0.04620626f, 0.0f)
        val p1x = r * lerp(0.5f, 0.618f)
        val p1y = r * lerp(0.1339746f, 0.094f)
        val m1x = r * lerp(0.34798079f, 0.35747747f)
        val m1y = r * lerp(0.22174293f, 0.18625587f)

        path.moveTo(ext, 0f)
        path.lineTo(w - ext, 0f)
        path.cubicTo(w - c1, 0f, w - c2x, c2y, w - p1x, p1y)
        path.cubicTo(w - m1x, m1y, w - m1y, m1x, w - p1y, p1x)
        path.cubicTo(w - c2y, c2x, w, c1, w, ext)

        path.lineTo(w, h - ext)
        path.cubicTo(w, h - c1, w - c2y, h - c2x, w - p1y, h - p1x)
        path.cubicTo(w - m1y, h - m1x, w - m1x, h - m1y, w - p1x, h - p1y)
        path.cubicTo(w - c2x, h - c2y, w - c1, h, w - ext, h)

        path.lineTo(ext, h)
        path.cubicTo(c1, h, c2x, h - c2y, p1x, h - p1y)
        path.cubicTo(m1x, h - m1y, m1y, h - m1x, p1y, h - p1x)
        path.cubicTo(c2y, h - c2x, 0f, h - c1, 0f, h - ext)

        path.lineTo(0f, ext)
        path.cubicTo(0f, c1, c2y, c2x, p1y, p1x)
        path.cubicTo(m1y, m1x, m1x, m1y, p1x, p1y)
        path.cubicTo(c2x, c2y, c1, 0f, ext, 0f)
        path.close()
        return Outline.Generic(path)
    }
}
