// 以私有字形路径离屏生成终稿，校验逐字墨迹和所有装饰的真实像素边界。
package dev.codaomni.android.ui.screens

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

internal data class Glyph(val path: Path, val bounds: RectF, val word: Int)
private data class Typeset(val glyphs: List<Glyph>, val balance: Float, val size: Float)

private fun line(
    text: String,
    id: ArtisticWordmarkId,
    fonts: Map<WordmarkGlyphStyle, DisplayFont>,
    size: Float,
): List<Glyph> {
    val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply { textSize = size }
    val glyphs = mutableListOf<Glyph>()
    var cursor = 0f
    var word = 0
    text.forEachIndexed { i, ch ->
        if (ch == ' ') {
            cursor += size * (if (id == PUNK_CUTOUT_RANSOM) .62f else .29f)
            word++
            return@forEachIndexed
        }
        val style = if (id == PUNK_CUTOUT_RANSOM && word == 1) WordmarkGlyphStyle.GRUNGE_MARKER else id.glyph
        val font = fonts.getValue(style)
        paint.typeface = font.typeface
        if (!font.covers(ch.code) || !paint.hasGlyph(ch.toString())) return emptyList()
        val progress = i.toFloat() / (text.length - 1).coerceAtLeast(1)
        val y = when (id) {
            VOGUE_HAIRLINE_SERIF -> (sin(progress * 6.28f) * size * .15f)
            VINYL_ARC_CREST -> (progress - .5f) * (progress - .5f) * size * 1.7f
            PUNK_CUTOUT_RANSOM -> if (word == 0) 0f else size * .08f
            else -> 0f
        }
        val path = Path()
        paint.getTextPath(text, i, i + 1, 0f, y, path)
        val bounds = RectF()
        path.computeBounds(bounds, true)
        if (bounds.isEmpty) return emptyList()
        path.offset(cursor - bounds.left, 0f)
        bounds.offset(cursor - bounds.left, 0f)
        glyphs.add(Glyph(path, bounds, word))
        cursor = bounds.right + max(2f, size * if (id == CYBER_HUD_TERMINAL) .14f else .06f)
    }
    return glyphs
}

internal fun List<Glyph>.inkBounds(): RectF = RectF().also { rect -> forEach { rect.union(it.bounds) } }

private fun typeset(
    text: String,
    id: ArtisticWordmarkId,
    fonts: Map<WordmarkGlyphStyle, DisplayFont>,
    size: Float,
    density: Float,
): Typeset? {
    fun row(s: String) = line(s, id, fonts, size)
    if (id != BOWIE_GEOMETRIC_STACK) return row(text).takeIf { it.isNotEmpty() }?.let { Typeset(it, 1f, size) }
    val rows = text.indices.filter { text[it] == ' ' }.map {
        row(text.substring(0, it)) to row(text.substring(it + 1))
    }.filter { (a, b) -> a.isNotEmpty() && b.isNotEmpty() }
    val (a, b) = rows.minByOrNull { (a, b) -> max(a.last().bounds.right, b.last().bounds.right) } ?: return null
    val upper = a.inkBounds()
    val lower = b.inkBounds()
    b.forEach {
        val dx = upper.centerX() - lower.centerX()
        val dy = upper.bottom + 8 * density - lower.top
        it.path.offset(dx, dy)
        it.bounds.offset(dx, dy)
    }
    return Typeset(a + b, min(upper.width(), lower.width()) / max(upper.width(), lower.width()), size)
}

internal class WordmarkRenderer(private val fonts: ArtisticWordmarkFonts) {
    fun render(id: ArtisticWordmarkId, text: String, colors: PosterColors, slot: WordmarkSlot, seed: Long): TitleDecision {
        fun plain(reason: Reject) = TitleDecision.Plain(reason)
        val styles = mutableSetOf(id.glyph)
        if (id == PUNK_CUTOUT_RANSOM) styles += WordmarkGlyphStyle.GRUNGE_MARKER
        val loaded = styles.associateWith { fonts.load(it) ?: return plain(Reject.FONT_UNAVAILABLE) }
        val density = slot.density
        val scaled = density * slot.fontScale
        val minimum = (if (id.tier == Tier.C) 28 else 22) * scaled
        val target = (if (id == BOWIE_GEOMETRIC_STACK) 28 else 36) * scaled
        val design = (if (id == BOWIE_GEOMETRIC_STACK) 38 else 48) * scaled
        var layout = typeset(text, id, loaded, design, density) ?: return plain(Reject.GLYPH_MISSING)
        val bounds = layout.glyphs.inkBounds()
        val pad = ceil(2 * density).toInt()
        val ratio = min((slot.width - pad * 2) / bounds.width(), (slot.height - pad * 2) / bounds.height())
        var fitted = min(1f, ratio) * design
        if (fitted < minimum) fitted = minimum
        repeat(3) {
            if (layout.size != fitted) layout = typeset(text, id, loaded, fitted, density) ?: return plain(Reject.GLYPH_MISSING)
            val core = layout.glyphs.inkBounds()
            if (core.width() <= slot.width && core.height() <= slot.height) {
                val guard = ceil(40f * density).toInt()
                val w = ceil(core.width()).toInt() + guard * 2
                val h = ceil(core.height()).toInt() + guard * 2
                if (w.toLong() * h > 4_000_000) return plain(Reject.NO_SPACE)
                val offsetX = guard - core.left
                val offsetY = guard - core.top
                val layer = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                try {
                    val canvas = Canvas(layer)
                    canvas.translate(offsetX, offsetY)
                    val art = WordmarkMaterial(canvas, id, colors, density, seed, layout.glyphs)
                    art.decorate()
                    val check = art.paintAndVerify(layer, offsetX, offsetY)
                    if (check < .75f) return plain(if (check < 0) Reject.COLOR_CONFLICT else Reject.UNREADABLE)
                    val visible = scanAlpha(layer) ?: return plain(Reject.UNREADABLE)
                    val extension = visible.bottom - ceil(core.bottom + offsetY).toInt()
                    if (extension > 16 * density) return plain(Reject.UNREADABLE)
                    visible.inset(-pad, -pad)
                    if (visible.left <= 0 || visible.top <= 0 || visible.right >= w || visible.bottom >= h) return plain(Reject.NO_SPACE)
                    if (visible.width() <= slot.width && visible.height() <= slot.height) {
                        val final = Bitmap.createBitmap(layer, visible.left, visible.top, visible.width(), visible.height())
                        val geometry = .70 * min(1f, fitted / target) + .30 * layout.balance
                        return TitleDecision.Poster(
                            RenderPlan(id, final.asImageBitmap(), colors, slot, geometry, seed, check, extension),
                        )
                    }
                    val shrink = min(slot.width.toFloat() / visible.width(), slot.height.toFloat() / visible.height())
                    fitted = max(minimum, fitted * shrink * .97f)
                } finally {
                    layer.recycle()
                }
            } else {
                fitted = max(minimum, fitted * .96f)
            }
            if (layout.size == fitted) return plain(Reject.NO_SPACE)
        }
        return plain(Reject.NO_SPACE)
    }
}

private fun scanAlpha(bitmap: Bitmap): android.graphics.Rect? {
    val bounds = android.graphics.Rect()
    val row = IntArray(bitmap.width)
    for (y in 0 until bitmap.height) {
        bitmap.getPixels(row, 0, row.size, 0, y, row.size, 1)
        val left = row.indexOfFirst { it ushr 24 >= 8 }
        if (left >= 0) bounds.union(left, y, row.indexOfLast { it ushr 24 >= 8 } + 1, y + 1)
    }
    return bounds.takeUnless { it.isEmpty }
}
