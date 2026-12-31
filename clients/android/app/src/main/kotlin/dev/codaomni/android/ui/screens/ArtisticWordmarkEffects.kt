// 海报材质按装饰、保护底和完整字芯的次序绘制，所有采样使用同一组实际轮廓。
package dev.codaomni.android.ui.screens

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import kotlin.math.max
import kotlin.random.Random

internal class WordmarkMaterial(
    private val canvas: Canvas,
    private val id: ArtisticWordmarkId,
    private val colors: PosterColors,
    private val d: Float,
    seed: Long,
    private val glyphs: List<Glyph>,
) {
    private val rng = Random(seed)
    private val box = glyphs.inkBounds()
    private val ink = colors.ink
    private val bg = colors.backdrop
    private val neutral = neutralOn(bg)
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private fun brush(color: Color) = paint.apply {
        shader = null
        this.color = color.toArgb()
        style = Paint.Style.FILL
        strokeWidth = d
    }
    private fun band(rect: RectF, fill: Color, jagged: Boolean = false) {
        val path = Path()
        for (side in 0..1) {
            for (i in 0..36) {
                val x = rect.left + rect.width() * (if (side == 0) i else 36 - i) / 36f
                val y = (if (side == 0) rect.top else rect.bottom) + (rng.nextFloat() - .5f) * (if (jagged) 5 else 1) * d
                if (side == 0 && i == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
        }
        path.close()
        canvas.drawPath(path, brush(fill))
    }

    private fun echo(dx: Float, dy: Float, color: Color) {
        canvas.save()
        canvas.translate(dx * d, dy * d)
        glyphs.forEach { canvas.drawPath(it.path, brush(color)) }
        canvas.restore()
    }

    fun decorate() {
        val l = box.left
        val r = box.right
        val t = box.top
        val b = box.bottom
        when (id) {
            CYBER_GLITCH_SPLIT -> {
                repeat(5) {
                    canvas.save()
                    val y = t + box.height() * it / 5
                    canvas.clipRect(l - 9 * d, y, r + 9 * d, y + box.height() * .14f)
                    echo(if (it % 2 == 0) -4f else 5f, 0f, if (it % 2 == 0) Color.Cyan else Color.Magenta)
                    canvas.restore()
                }
            }
            CYBER_NEON_TUBE -> {
                val glow = brush(ink)
                glow.setShadowLayer(5 * d, 0f, 0f, ink.toArgb())
                glyphs.forEach { canvas.drawPath(it.path, glow) }
                glow.clearShadowLayer()
            }
            CYBER_HUD_TERMINAL -> {
                for (x in listOf(l - 12 * d, r + 12 * d)) for (y in listOf(t - 8 * d, b + 8 * d)) {
                    canvas.drawLine(x, y, x + (if (x < l) 9 else -9) * d, y, brush(ink))
                    canvas.drawLine(x, y, x, y + (if (y < t) 7 else -7) * d, brush(ink))
                }
                repeat(7) { canvas.drawCircle(box.centerX() + (it - 3) * 5 * d, t - 8 * d, d, brush(ink)) }
            }
            SYNTHWAVE_CHROME -> echo(2f, 3f, Color(0xFF9B32BA))
            NIRVANA_TALL_SERIF, BOWIE_GEOMETRIC_STACK, ULTRA_THIN_MODERN, HOLOGRAPHIC_PRISM_FOIL -> Unit
            VOGUE_HAIRLINE_SERIF -> {
                val path = Path().apply {
                    moveTo(l, b + 6 * d)
                    cubicTo(l + box.width() * .38f, b - 6 * d, r - box.width() * .38f, b + 16 * d, r, b + 4 * d)
                }
                canvas.drawPath(path, brush(ink).apply { style = Paint.Style.STROKE })
            }
            EDITORIAL_DROP_CAP -> {
                for (y in listOf(t - 6 * d, b + 6 * d)) {
                    canvas.drawLine(l - 4 * d, y, r + 4 * d, y, brush(ink))
                    canvas.drawLine(l + 2 * d, y + 2 * d, r - 2 * d, y + 2 * d, brush(ink.copy(alpha = .5f)))
                }
                for (x in listOf(l - 10 * d, r + 10 * d)) {
                    canvas.save()
                    canvas.rotate(45f, x, box.centerY())
                    canvas.drawRect(x - 4 * d, box.centerY() - 4 * d, x + 4 * d, box.centerY() + 4 * d, brush(ink))
                    canvas.restore()
                }
            }
            PUNK_CUTOUT_RANSOM -> for (i in 0..1) {
                val bounds = glyphs.filter { it.word == i }.inkBounds()
                bounds.inset(-6 * d, -6 * d)
                band(bounds, if (i == 0) Color.White else Color.Black, true)
            }
            INK_BRUSH_SLASH -> {
                band(RectF(l - 9 * d, t - 6 * d, r + 9 * d, b + 6 * d), ink, true)
                repeat(36) {
                    val x = if (it % 2 == 0) l - 8 * d else r + 8 * d
                    val y = t + rng.nextFloat() * box.height()
                    canvas.drawLine(x - rng.nextFloat() * 12 * d, y, x + rng.nextFloat() * 12 * d, y - 2 * d, brush(ink))
                }
            }
            ACDC_WARM_BEVEL_3D -> repeat(5) { echo(it * .48f, it * .78f, Color(0xFF874112)) }
            CHROME_LIQUID_METAL, MOLTEN_LIQUID_BLOB -> glyphs.forEach {
                val x = it.bounds.centerX()
                val y = it.bounds.bottom
                val drop = y + (4 + rng.nextFloat() * 7) * d
                val color = if (id == CHROME_LIQUID_METAL) ink else Color(0xFF63A7F5)
                canvas.drawLine(x, y - 3 * d, x, drop, brush(color).apply { strokeWidth = 1.6f * d })
                canvas.drawCircle(x, drop, (if (id == CHROME_LIQUID_METAL) 1.5f else 3f) * d, brush(color))
            }
            OBSIDIAN_CARVED_EMBOSS -> {
                band(RectF(l - 9 * d, t - 7 * d, r + 9 * d, b + 10 * d), Color.White, true)
                var x = l
                while (x < r) {
                    canvas.drawLine(x, b + 5 * d, x, b + 7 * d, brush(Color.Black))
                    x += (1.5f + rng.nextFloat() * 3f) * d
                }
            }
            VINYL_ARC_CREST -> repeat(3) {
                val y = b + (3 + 2 * it) * d
                canvas.drawLine(l + it * 7 * d, y, r - it * 7 * d, y, brush(ink.copy(alpha = .55f)))
            }
            VINTAGE_FILM_35MM -> {
                echo(-3f, -1f, Color(0xBAEF9A66))
                echo(3f, 1f, Color(0xA376B9D3))
                repeat(5) {
                    val y = t + it * box.height() / 5
                    canvas.drawRect(r + 7 * d, y, r + 11 * d, y + 3 * d, brush(ink))
                }
            }
            TECH_PARTICLE_DISSOLVE, TECH_STIPPLE_NOISE, RETRO_8BIT_ARCADE -> particles()
            FROST_ICE_CRYSTAL, INFERNO_EMBER_FLAME -> glyphs.forEach {
                val frost = id == FROST_ICE_CRYSTAL
                repeat(4) { index ->
                    val x = it.bounds.left + (index + .5f) * it.bounds.width() / 4f
                    val y = if (frost) it.bounds.bottom else it.bounds.top
                    val spike = (4f + rng.nextFloat() * (if (frost) 8f else 14f)) * d * (if (frost) 1 else -1)
                    val tip = Path().apply {
                        moveTo(x - 2 * d, y)
                        if (frost) lineTo(x, y + spike) else quadTo(x - 4 * d, y + spike / 2, x + 3 * d, y + spike)
                        lineTo(x + 2 * d, y)
                        close()
                    }
                    canvas.drawPath(tip, brush(ink.copy(alpha = .76f)))
                    if (!frost) canvas.drawCircle(x + 5 * d, y + spike - 4 * d, d * .72f, brush(ink))
                }
            }
        }
    }

    private fun particles() {
        val arcade = id == RETRO_8BIT_ARCADE
        val noise = id == TECH_STIPPLE_NOISE
        if (arcade) echo(3f, 4f, Color(0xFFAB45C2))
        glyphs.forEach { glyph ->
            val bounds = glyph.bounds
            repeat(if (arcade) 5 else if (noise) 110 else 44) {
                val x = if (noise || arcade) bounds.left + rng.nextFloat() * bounds.width()
                    else bounds.right + rng.nextFloat() * 16 * d
                val y = if (noise || arcade) (if (it % 2 == 0) bounds.top else bounds.bottom) +
                    (rng.nextFloat() - .5f) * 18 * d else bounds.top + rng.nextFloat() * bounds.height()
                val radius = if (arcade) d * 1.5f else (.25f + rng.nextFloat() * .65f) * d
                val color = if (id == TECH_PARTICLE_DISSOLVE) ink else if (it % 2 == 0) Color.Cyan else ink
                val p = brush(color.copy(alpha = .28f + rng.nextFloat() * .65f))
                if (noise) canvas.drawCircle(x, y, radius, p)
                else canvas.drawRect(x - radius, y - radius, x + radius, y + radius, p)
            }
        }
    }

    private fun substrate(g: Glyph) = when (id) {
        OBSIDIAN_CARVED_EMBOSS -> Color.White
        PUNK_CUTOUT_RANSOM -> if (g.word == 0) Color.White else Color.Black
        INK_BRUSH_SLASH -> ink
        else -> bg
    }

    private fun fill(g: Glyph): Paint {
        val base = substrate(g)
        val front = if (base != bg || id == INK_BRUSH_SLASH) neutralOn(base) else ink
        val tones = when (id) {
            SYNTHWAVE_CHROME -> listOf(Color.Cyan, front, Color(0xFFEA72ED), front)
            HOLOGRAPHIC_PRISM_FOIL -> listOf(Color.Cyan, Color(0xFFFC8AFF), Color.Yellow, Color.Cyan)
            MOLTEN_LIQUID_BLOB -> listOf(Color(0xFF859BFF), front, Color.Cyan)
            ACDC_WARM_BEVEL_3D, FROST_ICE_CRYSTAL, INFERNO_EMBER_FLAME -> listOf(ink, neutral, ink, neutral)
            ULTRA_THIN_MODERN -> listOf(front, lerp(front, bg, .18f), front, lerp(front, bg, .12f))
            RETRO_8BIT_ARCADE -> listOf(Color.Cyan, front, Color.Yellow)
            TECH_STIPPLE_NOISE -> listOf(Color.Cyan, front, Color(0xFFF1BCFF))
            else -> return brush(front)
        }
        val stops = tones.map {
            (if (computeContrastRatio(it, base) >= 3.6f) it else lerp(front, it, .18f)).toArgb()
        }.toIntArray()
        return brush(front).apply {
            shader = LinearGradient(
                box.left, box.top, if (id == HOLOGRAPHIC_PRISM_FOIL) box.right else box.left, box.bottom, stops,
                if (stops.size == 4 && id != HOLOGRAPHIC_PRISM_FOIL) floatArrayOf(0f, .48f, .49f, 1f) else null,
                Shader.TileMode.CLAMP,
            )
        }
    }

    // 先保留独立的填充层，所有装饰都在其下方。切片和网格只改变字芯亮度，不挖去笔画。
    fun paintAndVerify(layer: Bitmap, dx: Float, dy: Float): Float {
        val core = Bitmap.createBitmap(layer.width, layer.height, Bitmap.Config.ARGB_8888)
        val mask = Bitmap.createBitmap(layer.width, layer.height, Bitmap.Config.ARGB_8888)
        try {
            val marker = Canvas(mask)
            val target = Canvas(core)
            marker.translate(dx, dy)
            target.translate(dx, dy)
            glyphs.forEach { g ->
                marker.drawPath(g.path, brush(Color.White))
                target.drawPath(g.path, fill(g))
                when (id) {
                    TECH_STIPPLE_NOISE, RETRO_8BIT_ARCADE, ULTRA_THIN_MODERN -> texture(target, g)
                    else -> Unit
                }
            }
            val retention = verifyGlyphMasks(layer, core, mask, glyphs, dx, dy, ::substrate)
            if (retention >= .75f) Canvas(layer).drawBitmap(core, 0f, 0f, null)
            return retention
        } finally {
            mask.recycle()
            core.recycle()
        }
    }

    private fun texture(target: Canvas, glyph: Glyph) {
        val rect = glyph.bounds
        target.save()
        target.clipPath(glyph.path)
        val light = neutral == Color.White
        val shade = when (id) {
            ULTRA_THIN_MODERN -> if (light) Color(0xFFACACAC) else Color(0xFF494949)
            else -> if (light) Color(0xFF65CED8) else Color(0xFF174A62)
        }
        val p = brush(if (computeContrastRatio(shade, bg) >= 3.1f) shade else ink)
        if (id == ULTRA_THIN_MODERN) {
            val fold = Path().apply {
                moveTo(rect.left, rect.top)
                lineTo(rect.right, rect.centerY())
                lineTo(rect.left, rect.bottom)
                close()
            }
            target.drawPath(fold, p)
        } else {
            val grid = if (id == TECH_STIPPLE_NOISE) max(2f, d * 1.65f) else max(2f, d * 3f)
            var y = rect.top
            while (y < rect.bottom) {
                var x = rect.left
                while (x < rect.right) {
                    if (id == TECH_STIPPLE_NOISE) {
                        target.drawCircle(x, y, grid * (.2f + rng.nextFloat() * .28f), p)
                    } else {
                        target.drawRect(x, y, x + grid * .84f, y + grid * .84f, p)
                    }
                    x += grid
                }
                y += grid
            }
        }
        target.restore()
    }
}
