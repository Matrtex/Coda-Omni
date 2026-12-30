// 黑胶保持静止，只旋转封套。两面共享同一连续曲率落影与稳定图层拓扑，翻转全程与收尾零抽搐、零硬切。
package dev.codaomni.android.ui.components

import android.graphics.BlurMaskFilter
import android.graphics.Matrix
import android.os.Build
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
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

internal fun sleeveAngle(q: Float): Float = 180f * q.coerceIn(0f, 1f)

internal fun sleeveSide(q: Float, width: Float): Int {
    val angle = sleeveAngle(q)
    return when {
        angle == 90f || width * abs(cos(angle * PI / 180.0)) < 1.0 -> 0
        angle < 90f -> -1
        else -> 1
    }
}

internal fun sleeveLift(q: Float): Float {
    val clamped = q.coerceIn(0f, 1f)
    if (clamped <= 0f || clamped >= 1f) return 0f
    val s = sin(PI * clamped).toFloat()
    return s * s
}

internal data class SleeveShadowMetrics(
    val scaleX: Float,
    val scaleY: Float,
    val contactDyDp: Float,
    val contactAlpha: Float,
    val ambientDyDp: Float,
    val ambientAlpha: Float,
    val liftDyDp: Float,
    val liftAlpha: Float,
)

/** 连续计算封套在不同翻转相位下的落影几何与透明度，确保 0°→90°→180°→0° 全程 C¹ 平滑无阶跃。 */
internal fun sleeveShadowMetrics(q: Float, isLight: Boolean, reduced: Boolean): SleeveShadowMetrics {
    val clamped = q.coerceIn(0f, 1f)
    val u = if (reduced) 0f else sleeveLift(clamped)
    val cosAbs = if (reduced) 1f else abs(cos(sleeveAngle(clamped) * PI / 180.0)).toFloat()
    val scaleY = 1f + 0.018f * u
    val scaleX = maxOf(0.025f, cosAbs) * scaleY
    val contactBase = if (isLight) 0.085f else 0.22f
    val ambientBase = if (isLight) 0.135f else 0.34f
    val liftBase = if (isLight) 0.085f else 0.20f
    return SleeveShadowMetrics(
        scaleX = scaleX,
        scaleY = scaleY,
        contactDyDp = 1.5f + 1.5f * u,
        contactAlpha = contactBase * (1f - 0.65f * u) * (0.25f + 0.75f * cosAbs),
        ambientDyDp = 4.5f + 3.5f * u,
        ambientAlpha = ambientBase * (1f - 0.25f * u) * (0.35f + 0.65f * cosAbs),
        liftDyDp = 8.0f + 4.0f * u,
        liftAlpha = liftBase * u * (0.45f + 0.55f * cosAbs),
    )
}

/** 绘制严格贴合 IosSquircleShape 连续曲率轮廓的柔和多层落影，避免硬件 shadowElevation 在 3D rotationY 下的透视畸变与硬裁切。 */
@Composable
internal fun SleeveShadowCanvas(
    shape: IosSquircleShape,
    isLight: Boolean,
    reduced: Boolean,
    phaseProvider: () -> Float,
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
        val liftPaint = makePaint(18.dp)
        val fallbackScale = if (supportsBlur) 1f else 0.32f

        onDrawBehind {
            val metrics = sleeveShadowMetrics(phaseProvider(), isLight, reduced)
            val canvas = drawContext.canvas.nativeCanvas
            val cx = size.width * 0.5f
            val cy = size.height * 0.5f

            fun drawLayer(paint: android.graphics.Paint, alpha: Float, dyDp: Float, insetPx: Float) {
                val effectiveAlpha = alpha * fallbackScale
                if (effectiveAlpha <= 0.0005f) return
                val insetScaleX = ((size.width - insetPx * 2f) / size.width.coerceAtLeast(1f)).coerceAtLeast(0.5f)
                val insetScaleY = ((size.height - insetPx * 2f) / size.height.coerceAtLeast(1f)).coerceAtLeast(0.5f)
                matrix.setScale(metrics.scaleX * insetScaleX, metrics.scaleY * insetScaleY, cx, cy)
                matrix.postTranslate(0f, dyDp.dp.toPx())
                basePath.transform(matrix, transformedPath)
                paint.color = Color.Black.copy(alpha = effectiveAlpha).toArgb()
                canvas.drawPath(transformedPath, paint)
            }

            drawLayer(liftPaint, metrics.liftAlpha, metrics.liftDyDp, 1.5.dp.toPx())
            drawLayer(ambientPaint, metrics.ambientAlpha, metrics.ambientDyDp, 1.dp.toPx())
            drawLayer(contactPaint, metrics.contactAlpha, metrics.contactDyDp, 0.5.dp.toPx())
        }
    })
}

@Composable
internal fun RecordSleeve(art: ImageBitmap, side: Dp, spec: LiquidGlassSpec, turn: SleeveTurn) {
    val shape = remember { IosSquircleShape(SleeveCornerRadius) }
    val effects = LocalRenderEffects.current
    val reduced = turn.reduced
    val phase = turn.phase
    Box(Modifier.size(side)) {
        SleeveShadowCanvas(
            shape = shape,
            isLight = spec.isLight,
            reduced = reduced,
            phaseProvider = { phase.value },
            modifier = Modifier.matchParentSize(),
        )
        for (back in listOf(false, true)) {
            Box(Modifier.matchParentSize().graphicsLayer {
                val q = phase.value
                val face = sleeveSide(q, size.width)
                alpha = if (reduced) {
                    if (back) q.coerceIn(0f, 1f) else 1f
                } else if (face == (if (back) 1 else -1)) 1f else 0f
                val u = if (reduced) 0f else sleeveLift(q)
                cameraDistance = maxOf(1f, size.width * 6f)
                transformOrigin = TransformOrigin.Center
                rotationY = if (reduced) 0f else sleeveAngle(q) - (if (back) 180f else 0f)
                scaleX = 1f + 0.018f * u
                scaleY = scaleX
                translationY = -4.dp.toPx() * u
                shadowElevation = 0f
                compositingStrategy = CompositingStrategy.Auto
                this.shape = shape
                clip = true
            }.drawWithContent {
                drawContent()
                if (!effects || reduced) return@drawWithContent
                val p = phase.value.coerceIn(0f, 1f)
                val u = sleeveLift(p)
                if (u < .001f) return@drawWithContent
                val x = size.width * (-.12f + 1.24f * p)
                val half = .11f * size.width
                val highlight = Color.White.copy((if (spec.isLight) .1f else .06f) * u)
                rotate(12f, Offset(x, center.y)) {
                    drawRect(
                        Brush.horizontalGradient(listOf(Color.Transparent, highlight, Color.Transparent), x - half, x + half),
                        Offset(x - half, -center.y),
                        androidx.compose.ui.geometry.Size(half * 2, size.height * 2),
                    )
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
