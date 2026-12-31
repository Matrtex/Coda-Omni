// 按唱片封套的连续圆角轮廓绘制接触阴影和环境阴影。
package dev.codaomni.android.ui.components

import android.graphics.BlurMaskFilter
import android.graphics.Matrix
import android.os.Build
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.unit.*

internal val SleeveCornerRadius = 10.dp

@Composable
internal fun SleeveShadowCanvas(
    shape: IosSquircleShape,
    isLight: Boolean,
    modifier: Modifier = Modifier,
) {
    Spacer(modifier.drawWithCache {
        val basePath = android.graphics.Path().apply {
            when (val outline = shape.createOutline(size, layoutDirection, this@drawWithCache)) {
                is Outline.Generic -> set(outline.path.asAndroidPath())
                is Outline.Rounded -> {
                    val rr = outline.roundRect
                    addRoundRect(
                        rr.left, rr.top, rr.right, rr.bottom,
                        rr.topLeftCornerRadius.x, rr.topLeftCornerRadius.y,
                        android.graphics.Path.Direction.CW,
                    )
                }
                is Outline.Rectangle -> addRect(
                    outline.rect.left, outline.rect.top, outline.rect.right, outline.rect.bottom,
                    android.graphics.Path.Direction.CW,
                )
            }
        }
        val transformedPath = android.graphics.Path()
        val matrix = Matrix()
        val supportsBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P
        fun makePaint(blurDp: Dp): android.graphics.Paint =
            android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply {
                style = android.graphics.Paint.Style.FILL
                if (supportsBlur) {
                    maskFilter = BlurMaskFilter(blurDp.toPx().coerceAtLeast(1f), BlurMaskFilter.Blur.NORMAL)
                }
            }
        val contactPaint = makePaint(4.dp)
        val ambientPaint = makePaint(11.dp)
        val fallbackScale = if (supportsBlur) 1f else 0.32f

        onDrawBehind {
            val canvas = drawContext.canvas.nativeCanvas
            val cx = size.width * 0.5f
            val cy = size.height * 0.5f

            fun drawLayer(paint: android.graphics.Paint, alpha: Float, dyDp: Float, insetPx: Float) {
                val effectiveAlpha = alpha * fallbackScale
                if (effectiveAlpha <= 0.0005f) return
                val insetScaleX = ((size.width - insetPx * 2f) / size.width.coerceAtLeast(1f)).coerceAtLeast(0.5f)
                val insetScaleY = ((size.height - insetPx * 2f) / size.height.coerceAtLeast(1f)).coerceAtLeast(0.5f)
                matrix.setScale(insetScaleX, insetScaleY, cx, cy)
                matrix.postTranslate(0f, dyDp.dp.toPx())
                basePath.transform(matrix, transformedPath)
                paint.color = Color.Black.copy(alpha = effectiveAlpha).toArgb()
                canvas.drawPath(transformedPath, paint)
            }

            drawLayer(ambientPaint, if (isLight) 0.135f else 0.34f, 4.5f, 1.dp.toPx())
            drawLayer(contactPaint, if (isLight) 0.085f else 0.22f, 1.5f, 0.5.dp.toPx())
        }
    })
}
