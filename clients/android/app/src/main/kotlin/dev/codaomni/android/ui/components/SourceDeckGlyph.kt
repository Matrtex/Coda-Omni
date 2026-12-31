// 账号叠卡平台小图标渲染与通用位图单色剪影识别：含底色/多色图标保留原貌，透明单色剪影白染。
package dev.codaomni.android.ui.components

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs

internal fun hasTransparentBitmapCorners(bitmap: Bitmap): Boolean {
    if (!bitmap.hasAlpha() || bitmap.width <= 0 || bitmap.height <= 0) return false
    val maxX = bitmap.width - 1
    val maxY = bitmap.height - 1
    return (bitmap.getPixel(0, 0) ushr 24) < 180 ||
        (bitmap.getPixel(maxX, 0) ushr 24) < 180 ||
        (bitmap.getPixel(0, maxY) ushr 24) < 180 ||
        (bitmap.getPixel(maxX, maxY) ushr 24) < 180
}

/**
 * 通用判断图标是否为透明单色剪影：
 * 仅当位图同时具备透明背景区域且不透明主体像素色相/明度一致时，才适合套用白色 SrcIn 着色；
 * 含底色与前景层次的图标（如圆角方形底+内嵌图形）一律保留原貌，防止被刷成纯白方块。
 */
internal fun isMonochromeAlphaGlyph(bitmap: Bitmap): Boolean {
    val w = bitmap.width
    val h = bitmap.height
    if (!bitmap.hasAlpha() || w <= 0 || h <= 0) return false
    val stepX = maxOf(1, w / 16)
    val stepY = maxOf(1, h / 16)
    var total = 0
    var transparent = 0
    var opaqueCount = 0
    var sumR = 0L
    var sumG = 0L
    var sumB = 0L
    val opaqueRgb = IntArray(((w + stepX - 1) / stepX) * ((h + stepY - 1) / stepY))
    var y = 0
    while (y < h) {
        var x = 0
        while (x < w) {
            val px = bitmap.getPixel(x, y)
            val a = px ushr 24
            total++
            if (a < 128) {
                transparent++
            } else if (a >= 220) {
                val r = (px ushr 16) and 0xFF
                val g = (px ushr 8) and 0xFF
                val b = px and 0xFF
                sumR += r
                sumG += g
                sumB += b
                opaqueRgb[opaqueCount++] = px and 0x00FFFFFF
            }
            x += stepX
        }
        y += stepY
    }
    if (total == 0 || opaqueCount == 0) return false
    if (transparent * 10 < total) return false
    val meanR = (sumR / opaqueCount).toInt()
    val meanG = (sumG / opaqueCount).toInt()
    val meanB = (sumB / opaqueCount).toInt()
    var divergent = 0
    for (i in 0 until opaqueCount) {
        val rgb = opaqueRgb[i]
        val r = (rgb ushr 16) and 0xFF
        val g = (rgb ushr 8) and 0xFF
        val b = rgb and 0xFF
        val diff = maxOf(abs(r - meanR), abs(g - meanG), abs(b - meanB))
        if (diff > 48) divergent++
    }
    return divergent * 50 <= opaqueCount
}

/** 平台小图标渲染：透明单色剪影统一白染，含底色/多色位图保留原貌，无图标时渲染细白透明圆圈通用字符。 */
@Composable
internal fun SourceDeckMonochromeGlyph(
    sourceId: String,
    name: String,
    iconUrl: String?,
    glyph: String?,
) {
    val logoBmp = rememberCachedArtwork(
        iconUrl?.takeIf { it.isNotBlank() },
        "deck-glyph-$sourceId",
        32,
    )
    val iconStyle = remember(logoBmp) {
        if (logoBmp == null) {
            false to false
        } else {
            runCatching {
                val ab = logoBmp.asAndroidBitmap()
                isMonochromeAlphaGlyph(ab) to hasTransparentBitmapCorners(ab)
            }.getOrDefault(false to false)
        }
    }
    val tintMonochrome = iconStyle.first
    val hasTransparentCorner = iconStyle.second
    if (logoBmp != null) {
        Image(
            bitmap = logoBmp,
            contentDescription = null,
            contentScale = ContentScale.Fit,
            colorFilter = if (tintMonochrome) ColorFilter.tint(Color.White, BlendMode.SrcIn) else null,
            modifier = Modifier
                .size(16.5.dp)
                .then(if (!hasTransparentCorner) Modifier.clip(CircleShape) else Modifier),
        )
        return
    }
    val label = glyph?.trim()?.takeIf { it.isNotEmpty() }?.take(1)
        ?: name.trim().take(1).ifEmpty { "♪" }
    Box(
        modifier = Modifier
            .size(16.5.dp)
            .border(1.25.dp, Color.White.copy(alpha = 0.94f), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = Color.White,
            fontSize = 9.sp,
            lineHeight = 10.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
        )
    }
}
