// 每个取景层独立缓存模糊与镜片特效，滚动只更新背景，几何或光学参数改变时才重建特效。
package dev.codaomni.android.ui.components

import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.unit.IntSize
import kotlin.math.ceil
import kotlin.math.roundToInt

internal data class LensParams(
    val size: Size,
    val density: Float,
    val light: Boolean,
    val radius: Float,
    val bleed: Int,
    val glow: Float = 0f,
    val tint: Float = 0f,
    val fade: Float = 0f,
    val center: Float = 0f,
    val halfWidth: Float = 0f,
    val expansion: Float = 1f,
    val tension: Float = 0f,
    val direction: Float = 1f,
)

internal class GlassLayerCache {
    private var lastLens: LensParams? = null
    private var lastRadius = Float.NaN
    private var lastRevision = -1L
    private var lastOrigin = Offset.Unspecified
    private var lastBounds = IntSize.Zero
    private var lastLight: Boolean? = null

    // 缓存属于绘制阶段，不写入快照状态，避免绘制过程再次触发重绘。
    fun updateLens(params: LensParams): Boolean {
        if (lastLens == params) return false
        lastLens = params
        return true
    }

    @RequiresApi(Build.VERSION_CODES.S)
    fun capture(
        scope: DrawScope, backdrop: LiquidGlassBackdropHost, origin: Offset,
        layer: GraphicsLayer, radius: Float, spec: LiquidGlassSpec,
    ): Int = with(scope) {
        val bleed = ceil(radius * 1.6f).toInt().coerceAtLeast(16)
        val bounds = IntSize(size.width.roundToInt() + bleed * 2, size.height.roundToInt() + bleed * 2)
        val relative = origin - backdrop.originInRoot
        val revision = backdrop.revision
        val radiusChanged = lastRadius != radius
        if (radiusChanged) {
            layer.renderEffect = RenderEffect.createBlurEffect(radius, radius, Shader.TileMode.CLAMP).asComposeRenderEffect()
            lastRadius = radius
        }
        if (radiusChanged || lastRevision != revision || lastOrigin != relative ||
            lastBounds != bounds || lastLight != spec.isLight) {
            layer.record(size = bounds) {
                drawRect(color = spec.pageCanvas)
                translate(bleed - relative.x, bleed - relative.y) { drawLayer(backdrop.layer) }
            }
            lastRevision = revision
            lastOrigin = relative
            lastBounds = bounds
            lastLight = spec.isLight
        }
        bleed
    }
}
