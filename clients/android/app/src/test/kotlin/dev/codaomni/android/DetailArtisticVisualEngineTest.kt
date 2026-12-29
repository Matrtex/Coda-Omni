// 验证真实内置字体、逐字填充、可见边界及固定种子材质。
package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.components.computePopularityLitBars
import dev.codaomni.android.ui.screens.*
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import dev.codaomni.shared.DetailMusicInfo
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class DetailArtisticVisualEngineTest {
    private val renderer by lazy {
        WordmarkRenderer(ArtisticWordmarkFonts(RuntimeEnvironment.getApplication().assets))
    }
    private val slot = WordmarkSlot(480, 120, 1f, 1f)
    private fun makeCoverPixels(pixelAt: (x: Int, y: Int) -> Color) = IntArray(576) { pixelAt(it % 24, it / 24).toArgb() }

    @Test
    fun coverMoodAnalyzerClassifiesMonochromeWarmNeonCoolAndDarkCorrectly() {
        val bwHighContrast = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFFEAEAEA) else Color(0xFF151515)
        }
        assertEquals(
            CoverVisualMood.MONOCHROME_HIGH_CONTRAST,
            analyzeCoverPixels(bwHighContrast, 24, 24, isLight = false).mood,
        )

        val cyberNeon = makeCoverPixels { x, y ->
            if ((x + y) % 5 == 0) Color(0xFF00F0FF) else Color(0xFF120B24)
        }
        assertEquals(
            CoverVisualMood.NEON_CYBER,
            analyzeCoverPixels(cyberNeon, 24, 24, isLight = false).mood,
        )

        val warmRetro = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFFC89D72) else Color(0xFF6B4C2D)
        }
        assertEquals(
            CoverVisualMood.WARM_RETRO,
            analyzeCoverPixels(warmRetro, 24, 24, isLight = false).mood,
        )

        val coolSerene = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFF8AB4CC) else Color(0xFF3E6882)
        }
        assertEquals(
            CoverVisualMood.COOL_SERENE,
            analyzeCoverPixels(coolSerene, 24, 24, isLight = false).mood,
        )
    }

    @Test
    fun popularityBarsScaleCorrectly() {
        assertEquals(0, computePopularityLitBars(0))
        assertEquals(1, computePopularityLitBars(5))
        assertEquals(3, computePopularityLitBars(50))
        assertEquals(5, computePopularityLitBars(82))
        assertEquals(6, computePopularityLitBars(100))
    }

    private fun render(id: ArtisticWordmarkId, title: String, bg: Color, seed: Long = 412L, area: WordmarkSlot = slot): RenderPlan {
        val colors = posterColors(id.ink, bg, 186f)
        val decision = renderer.render(id, title, colors, area, seed)
        assertTrue("$id $title $decision", decision is TitleDecision.Poster)
        return (decision as TitleDecision.Poster).plan
    }

    @Test
    fun nativePlansKeepEveryTemplateInsideInkBounds() {
        val sheet = Bitmap.createBitmap(1500, 8 * 154, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(sheet)
        val label = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 16f }
        val examples = listOf(
            "NEON ARC", "LUMEN", "SECTOR", "OUTRUN", "NIRVANA", "Solar Wave", "VELVET", "DAVID BOWIE",
            "FOLD", "PUNK ZINE", "BROKEN", "AC/DC", "STREET", "TRACK", "LUNA", "Cinema", "QUANTUM",
            "MERCURY", "GLACIER", "INFERNO", "ARCADE", "PRISM", "STARDUST",
        )
        for (bg in listOf(Color.White, Color(0xFF101723))) {
            canvas.drawColor(bg.toArgb())
            label.color = neutralOn(bg).toArgb()
            for ((index, id) in ArtisticWordmarkId.entries.withIndex()) {
                val title = examples[index]
                val plan = render(id, title, bg)
                val pixels = plan.bitmap.asAndroidBitmap()
                assertTrue(pixels.width <= slot.width && pixels.height <= slot.height)
                assertTrue(plan.retention >= .75f && plan.bottomExtension <= 16)
                for (x in 0 until pixels.width) {
                    assertTrue(pixels.getPixel(x, pixels.height - 1) ushr 24 < 8)
                    assertTrue(pixels.getPixel(x, 0) ushr 24 < 8)
                }
                val left = (index % 3) * 500f
                val top = (index / 3) * 154f
                canvas.drawBitmap(pixels, left + 250 - pixels.width / 2f, top + 80 - pixels.height / 2f, null)
                canvas.drawText("#" + id.number + " " + id.name, left + 14, top + 18, label)
            }
            System.getenv("CODA_RENDER_GALLERY_DIR")?.let { dir ->
                File(dir).mkdirs()
                File(dir, if (bg == Color.White) "light.png" else "dark.png").outputStream().use {
                    assertTrue(sheet.compress(Bitmap.CompressFormat.PNG, 100, it))
                }
            }
        }
    }

    @Test
    fun everyLengthLimitUsesNativeInkAndRejectsOverflow() {
        for (id in ArtisticWordmarkId.entries) {
            fun sample(n: Int): String {
                val text = "ASTRO".repeat(4).take(n)
                return if (id == BOWIE_GEOMETRIC_STACK || id == PUNK_CUTOUT_RANSOM) {
                    text.take(n / 2) + " " + text.drop(n / 2)
                } else text
            }
            assertNull(analyzeTitleText(sample(id.length.last + 1)).display(id))
            for (n in listOf(id.length.first, id.length.last)) {
                val display = checkNotNull(analyzeTitleText(sample(n)).display(id))
                val area = WordmarkSlot(800, 164, 1f, 1.3f)
                val result = render(id, display, Color.Black, Long.MAX_VALUE, area)
                assertTrue(result.retention >= .75f)
            }
        }
    }

    @Test
    fun retentionRequiresActualCoreEvenOverOpaqueDecoration() {
        fun bitmap() = Bitmap.createBitmap(20, 20, Bitmap.Config.ARGB_8888)
        val mask = bitmap().apply { eraseColor(android.graphics.Color.WHITE) }
        val layer = bitmap().apply { eraseColor(android.graphics.Color.WHITE) }
        val core = bitmap()
        val glyph = Glyph(android.graphics.Path(), android.graphics.RectF(0f, 0f, 20f, 20f), 0)
        fun retention() = verifyGlyphMasks(layer, core, mask, listOf(glyph), 0f, 0f) { Color.Black }
        assertTrue(retention() < .75f)
        core.eraseColor(android.graphics.Color.WHITE)
        assertEquals(1f, retention(), .001f)
        for (x in 5..14) for (y in 5..14) mask.setPixel(x, y, 0)
        assertTrue(retention() < .75f)
    }

    @Test
    fun stableParticlesAndEveryLetterVisible() {
        for (bg in listOf(Color.Black, Color.White)) {
            val area = WordmarkSlot(960, 260, 3f, 1f)
            fun draw(seed: Long) = render(TECH_STIPPLE_NOISE, "HHHHHH", bg, seed, area).bitmap.asAndroidBitmap()
            val first = draw(32)
            assertTrue(first.sameAs(draw(32)))
            assertFalse(first.sameAs(draw(33)))
            val cells = IntArray(6)
            for (x in 0 until first.width) for (y in 0 until first.height) {
                if (first.getPixel(x, y) ushr 24 > 192) cells[x * 6 / first.width]++
            }
            assertTrue(cells.min() > cells.max() * .65f)
        }
    }

    @Test
    fun noSystemFallbackNoForcedShrinking() {
        val colors = posterColors(InkMode.NEUTRAL, Color.Black, null)
        assertEquals(TitleDecision.Plain(Reject.GLYPH_MISSING),
            renderer.render(NIRVANA_TALL_SERIF, "A김", colors, slot, 1))
        assertEquals(TitleDecision.Plain(Reject.NO_SPACE),
            renderer.render(RETRO_8BIT_ARCADE, "MMMMMMMM", colors, slot.copy(width = 80), 1))
    }

    @Test
    fun productionWinnerRequiresRealSemanticAndGeometryEvidence() {
        val grid = makeCoverPixels { x, y -> if ((x+y)%4 == 0) Color.Cyan else Color(0xFF0A0D19) }
        val image = analyzeCoverPixels(grid, 24, 24, false, 320)
        val input = ArtisticThemeContext("Neon Arc", "123", DetailEntityKind.ARTIST, image, CoverOrigin.ARTIST,
            DetailMusicInfo(genres = listOf("glitch", "electronic")), "Neon Arc is a glitch duo")
        fun result(context: ArtisticThemeContext) = resolveArtisticWordmark(context, slot, Color.Black, renderer::render)
        assertEquals(CYBER_GLITCH_SPLIT, (result(input) as TitleDecision.Poster).plan.id)
        assertTrue(result(input.copy(description = "")) is TitleDecision.Plain)
        assertTrue(result(input.copy(cover = image.copy(shortEdge = 255))) is TitleDecision.Plain)
        val indie = input.copy(music = DetailMusicInfo(genres = listOf("indie")), description = "")
        assertEquals(Tier.A, (result(indie) as TitleDecision.Poster).plan.id.tier)
    }
}
