// 验证歌手/专辑/歌单详情页封面情绪分析引擎、41 套海报级艺术字确定性千人千面映射、克制点缀联动与全 41 套原生对比渲染。

package dev.codaomni.android

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.components.computePopularityLitBars
import dev.codaomni.android.ui.screens.ARTISTIC_WORDMARK_CATALOG
import dev.codaomni.android.ui.screens.AccentLinkagePolicy
import dev.codaomni.android.ui.screens.ArtisticWordmarkFonts
import dev.codaomni.android.ui.screens.ArtisticWordmarkId
import dev.codaomni.android.ui.screens.CoverVisualMood
import dev.codaomni.android.ui.screens.DetailEntityKind
import dev.codaomni.android.ui.screens.WordmarkRenderPalette
import dev.codaomni.android.ui.screens.analyzeCoverPixels
import dev.codaomni.android.ui.screens.buildTonePaletteFromAnalysis
import dev.codaomni.android.ui.screens.computeContrastRatio
import dev.codaomni.android.ui.screens.drawArtisticWordmarkToNativeCanvas
import dev.codaomni.android.ui.screens.extractDetailTonePalette
import dev.codaomni.android.ui.screens.resolveArtisticWordmark
import dev.codaomni.android.ui.screens.shouldEnableArtisticTitle
import dev.codaomni.android.ui.screens.renderTightWordmark
import dev.codaomni.android.ui.screens.detailDescription
import dev.codaomni.android.ui.screens.shouldTriggerAccentLinkage
import dev.codaomni.android.ui.screens.wordmarkSpecOf
import java.io.File
import java.io.FileOutputStream
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class DetailArtisticVisualEngineTest {
    private fun makeCoverPixels(
        width: Int = 24,
        height: Int = 24,
        pixelAt: (x: Int, y: Int) -> Color,
    ): IntArray {
        val arr = IntArray(width * height)
        for (y in 0 until height) {
            for (x in 0 until width) {
                arr[y * width + x] = pixelAt(x, y).toArgb()
            }
        }
        return arr
    }

    @Test
    fun descriptionDecodesMusicGenresWithoutConsumingLiteralText() {
        assertEquals("R&B / A&B\n<Live>", detailDescription("R&#38;B / A&amp;B\n<Live>"))
    }

    @Test
    fun catalogProvidesFortyOneUniqueModularTemplatesCoveringAllRequiredStyles() {
        assertEquals(41, ARTISTIC_WORDMARK_CATALOG.size)
        assertEquals(ARTISTIC_WORDMARK_CATALOG.size, ARTISTIC_WORDMARK_CATALOG.map { it.id }.toSet().size)
        assertTrue(ARTISTIC_WORDMARK_CATALOG.all { it.displayName.isNotBlank() })

        val ids = ARTISTIC_WORDMARK_CATALOG.map { it.id }.toSet()
        val required = listOf(
            ArtisticWordmarkId.CYBER_GLITCH_SPLIT,
            ArtisticWordmarkId.CYBER_NEON_TUBE,
            ArtisticWordmarkId.NIRVANA_TALL_SERIF,
            ArtisticWordmarkId.BOWIE_GEOMETRIC_STACK,
            ArtisticWordmarkId.GREENDAY_GRUNGE_POSTER,
            ArtisticWordmarkId.KORN_SCRATCH_DARK,
            ArtisticWordmarkId.ACDC_WARM_BEVEL_3D,
            ArtisticWordmarkId.CHROME_LIQUID_METAL,
            ArtisticWordmarkId.RHCP_CIRCULAR_EMBLEM,
            ArtisticWordmarkId.VINTAGE_FILM_35MM,
            ArtisticWordmarkId.ULTRA_THIN_MODERN,
            ArtisticWordmarkId.CJK_VERTICAL_SEAL,
            ArtisticWordmarkId.CJK_CALLIGRAPHY_SONG,
            ArtisticWordmarkId.CJK_STAGGERED_POETIC,
            ArtisticWordmarkId.EDITORIAL_DROP_CAP,
            ArtisticWordmarkId.BLOOD_DRIP_HORROR,
            ArtisticWordmarkId.TECH_PARTICLE_DISSOLVE,
            ArtisticWordmarkId.MOLTEN_LIQUID_BLOB,
            ArtisticWordmarkId.COMIC_POP_ACTION,
            ArtisticWordmarkId.BOTANICAL_LEAF_VINE,
            ArtisticWordmarkId.FROST_ICE_CRYSTAL,
            ArtisticWordmarkId.INFERNO_EMBER_FLAME,
            ArtisticWordmarkId.RETRO_8BIT_ARCADE,
            ArtisticWordmarkId.GRAFFITI_BUBBLE_STICKER,
            ArtisticWordmarkId.HOLOGRAPHIC_PRISM_FOIL,
            ArtisticWordmarkId.TECH_STIPPLE_NOISE,
        )
        for (id in required) {
            assertTrue("缺少核心风格模板: $id", id in ids)
        }
    }

    @Test
    fun coverMoodAnalyzerClassifiesMonochromeWarmNeonCoolAndDarkCorrectly() {
        val bwHighContrast = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFFEAEAEA) else Color(0xFF151515)
        }
        assertEquals(
            CoverVisualMood.MONOCHROME_HIGH_CONTRAST,
            analyzeCoverPixels(bwHighContrast, 24, 24, "nirvana", isLight = false).mood,
        )

        val cyberNeon = makeCoverPixels { x, y ->
            if ((x + y) % 5 == 0) Color(0xFF00F0FF) else Color(0xFF120B24)
        }
        assertEquals(
            CoverVisualMood.NEON_CYBER,
            analyzeCoverPixels(cyberNeon, 24, 24, "cyber-album", isLight = false).mood,
        )

        val warmRetro = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFFC89D72) else Color(0xFF6B4C2D)
        }
        assertEquals(
            CoverVisualMood.WARM_RETRO,
            analyzeCoverPixels(warmRetro, 24, 24, "green-day", isLight = false).mood,
        )

        val coolSerene = makeCoverPixels { _, y ->
            if (y < 12) Color(0xFF8AB4CC) else Color(0xFF3E6882)
        }
        assertEquals(
            CoverVisualMood.COOL_SERENE,
            analyzeCoverPixels(coolSerene, 24, 24, "ambient-sea", isLight = false).mood,
        )
    }

    @Test
    fun deterministicMappingIsStablePerEntityAndDiverseAcrossCatalog() {
        val warmCover = makeCoverPixels { _, _ -> Color(0xFF8C6239) }
        val analysis = analyzeCoverPixels(warmCover, 24, 24, "same-seed", isLight = false)

        val first = resolveArtisticWordmark("Green Day", "artist:greenday", DetailEntityKind.ARTIST, analysis)
        val second = resolveArtisticWordmark("Green Day", "artist:greenday", DetailEntityKind.ARTIST, analysis)
        assertEquals(first.template.id, second.template.id)
        assertEquals(first.accentLinked, second.accentLinked)
        assertEquals(first.seedHash, second.seedHash)

        val moods = listOf(
            analyzeCoverPixels(makeCoverPixels { _, y -> if (y < 12) Color(0xFFE8E8E8) else Color(0xFF121212) }, 24, 24, "m1", false),
            analyzeCoverPixels(makeCoverPixels { x, y -> if ((x + y) % 4 == 0) Color(0xFFFF1E8E) else Color(0xFF100A22) }, 24, 24, "m2", false),
            analyzeCoverPixels(makeCoverPixels { _, _ -> Color(0xFF9E6B43) }, 24, 24, "m3", false),
            analyzeCoverPixels(makeCoverPixels { _, _ -> Color(0xFF4C7D99) }, 24, 24, "m4", false),
            analyzeCoverPixels(makeCoverPixels { _, _ -> Color(0xFFE05D44) }, 24, 24, "m5", false),
        )
        val entities = listOf(
            Triple("Nirvana", "a1", DetailEntityKind.ARTIST),
            Triple("Korn", "a2", DetailEntityKind.ARTIST),
            Triple("AC/DC", "a3", DetailEntityKind.ARTIST),
            Triple("David Bowie", "a4", DetailEntityKind.ARTIST),
            Triple("Green Day", "a5", DetailEntityKind.ARTIST),
            Triple("Red Hot Chili Peppers", "a6", DetailEntityKind.ARTIST),
            Triple("Daft Punk", "a7", DetailEntityKind.ARTIST),
            Triple("Radiohead", "a8", DetailEntityKind.ARTIST),
            Triple("Pink Floyd", "a9", DetailEntityKind.ARTIST),
            Triple("周杰伦", "c1", DetailEntityKind.ARTIST),
            Triple("王菲", "c2", DetailEntityKind.ARTIST),
            Triple("山海经", "c3", DetailEntityKind.ALBUM),
            Triple("深夜城市电台", "c4", DetailEntityKind.PLAYLIST),
            Triple("八度空间", "c5", DetailEntityKind.ALBUM),
            Triple("Neon Pulse 2099", "p1", DetailEntityKind.PLAYLIST),
            Triple("Midnight Analog Tape", "p2", DetailEntityKind.ALBUM),
            Triple("Lost In Kyoto", "p3", DetailEntityKind.PLAYLIST),
            Triple("Silver Horizon", "p4", DetailEntityKind.ALBUM),
            Triple("东京夜航 CityPop", "c6", DetailEntityKind.PLAYLIST),
            Triple("落日飞车", "c7", DetailEntityKind.ARTIST),
        )
        val distinctTemplates = HashSet<ArtisticWordmarkId>()
        var linkedCount = 0
        var totalCases = 0
        entities.forEachIndexed { idx, (name, key, kind) ->
            val mood = moods[idx % moods.size]
            val plan = resolveArtisticWordmark(name, key, kind, mood)
            distinctTemplates.add(plan.template.id)
            if (plan.accentLinked) linkedCount++
            totalCases++
        }
        assertTrue("不同对象应覆盖足够丰富的风格模板（实际 ${distinctTemplates.size} 套）", distinctTemplates.size >= 10)
        assertTrue("点缀色联动比例应保持克制（当前 $linkedCount/$totalCases）", linkedCount in 1..(totalCases * 2 / 3))
    }

    @Test
    fun accentLinkageTriggersSelectivelyAndKeepsRestrainedNeutralPlayButtonElsewhere() {
        assertTrue(shouldTriggerAccentLinkage(AccentLinkagePolicy.MONOCHROME_LINK, CoverVisualMood.MONOCHROME_HIGH_CONTRAST))
        assertFalse(shouldTriggerAccentLinkage(AccentLinkagePolicy.MONOCHROME_LINK, CoverVisualMood.WARM_RETRO))
        assertTrue(shouldTriggerAccentLinkage(AccentLinkagePolicy.CYBER_OR_DARK_LINK, CoverVisualMood.NEON_CYBER))
        assertFalse(shouldTriggerAccentLinkage(AccentLinkagePolicy.CYBER_OR_DARK_LINK, CoverVisualMood.VIBRANT_POP))
        assertFalse(shouldTriggerAccentLinkage(AccentLinkagePolicy.RESTRAINED_NEUTRAL, CoverVisualMood.MONOCHROME_HIGH_CONTRAST))
        assertFalse(shouldTriggerAccentLinkage(AccentLinkagePolicy.RESTRAINED_NEUTRAL, CoverVisualMood.NEON_CYBER))

        val bwPixels = makeCoverPixels { _, y -> if (y < 10) Color(0xFFE0E0E0) else Color(0xFF1A1A1A) }
        val bwAnalysis = analyzeCoverPixels(bwPixels, 24, 24, "nirvana-bw", false)
        val tone = buildTonePaletteFromAnalysis(bwAnalysis, "nirvana-bw", "Nirvana", DetailEntityKind.ARTIST, false)
        assertTrue(computeContrastRatio(tone.accentColor, tone.canvasTop) >= 3.0f)

        val warmBmp = Bitmap.createBitmap(24, 24, Bitmap.Config.ARGB_8888).apply {
            eraseColor(Color(0xFF7B5734).toArgb())
        }.asImageBitmap()
        val warmTone = extractDetailTonePalette(warmBmp, "artist:green-day", "Green Day", DetailEntityKind.ARTIST, false)
        assertFalse(warmTone.accentLinked)
        assertEquals(Color(0xFAFFFFFF), warmTone.primaryButtonBg)
        assertNotEquals(warmTone.accentColor, warmTone.primaryButtonBg)
    }

    @Test
    fun popularChineseAndEnglishArtistsAlwaysEnableHighImpactArtisticTitlesAndPopularityBarsScaleCorrectly() {
        val hotArtists = listOf("林俊杰", "周杰伦", "薛之谦", "陈奕迅", "王菲", "邓紫棋", "Taylor Swift", "Nirvana", "Korn", "Green Day")
        for (artist in hotArtists) {
            assertTrue("热门歌手必须启用高辨识度艺术字: $artist", shouldEnableArtisticTitle(artist))
        }
        assertEquals(0, computePopularityLitBars(0))
        assertEquals(1, computePopularityLitBars(5))
        assertEquals(3, computePopularityLitBars(50))
        assertEquals(5, computePopularityLitBars(82))
        assertEquals(6, computePopularityLitBars(100))
    }

    @Test
    fun stippleRetainsEveryLetterAndRepeatsExactlyOnBothBackdrops() {
        val title = "HHHHHH"
        val width = 900
        val height = 200
        val spec = wordmarkSpecOf(ArtisticWordmarkId.TECH_STIPPLE_NOISE)
        for (bright in listOf(false, true)) {
            val backdrop = if (bright) Color.White else Color.Black
            val ink = if (bright) Color.Black else Color.White
            val cover = analyzeCoverPixels(makeCoverPixels { _, _ -> backdrop }, 24, 24, "repeat", bright)
            val plan = resolveArtisticWordmark(title, "repeat", DetailEntityKind.ARTIST, cover).copy(template = spec)
            val palette = WordmarkRenderPalette(ink, ink, Color.Cyan, backdrop, bright, false)
            fun render(seed: Long): IntArray {
                val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                bitmap.eraseColor(backdrop.toArgb())
                drawArtisticWordmarkToNativeCanvas(
                    Canvas(bitmap), width.toFloat(), height.toFloat(), title, plan.copy(seedHash = seed), palette, 3f,
                )
                return IntArray(width * height).also { bitmap.getPixels(it, 0, width, 0, 0, width, height) }
            }
            val pixels = render(plan.seedHash)
            assertTrue(pixels.contentEquals(render(plan.seedHash)))
            assertFalse(pixels.contentEquals(render(plan.seedHash + 1)))
            val columns = IntArray(width)
            for (i in pixels.indices) {
                val green = pixels[i] ushr 8 and 255
                if (if (bright) green < 110 else green > 145) columns[i % width]++
            }
            val left = columns.indexOfFirst { it > 3 }
            val right = columns.indexOfLast { it > 3 }
            assertTrue(left > 0 && right < width - 1 && right - left > width / 2)
            val cells = List(title.length) { i ->
                val start = left + (right - left + 1) * i / title.length
                val end = left + (right - left + 1) * (i + 1) / title.length
                columns.sliceArray(start until end).sum()
            }
            assertTrue("全词笔画应均匀清晰 $cells", cells.min() > cells.max() * .65f)
        }
    }

    @Test
    fun nativeCanvasRendersAllFortyOneTemplatesAndExportsFullPreviewSheets() {
        // 离线单测直接挂载真实内置 assets/fonts 开源展示字体目录，确保导出样张与真机渲染 1:1 一致。
        val fontDir = File("src/main/assets/fonts").takeIf { it.isDirectory }
            ?: File("app/src/main/assets/fonts").takeIf { it.isDirectory }
        if (fontDir != null) {
            ArtisticWordmarkFonts.overrideFontDirectory(fontDir)
        }
        val density = 2f
        val showcase = listOf(
            // 1–6: 经典参考图 DNA + 哥特棱面浮雕
            Triple("Nirvana", ArtisticWordmarkId.NIRVANA_TALL_SERIF, Color(0xFF6B6F74) to Color(0xFFF3C34B)),
            Triple("Korn", ArtisticWordmarkId.KORN_SCRATCH_DARK, Color(0xFF0A0B0E) to Color(0xFFFFFFFF)),
            Triple("AC/DC", ArtisticWordmarkId.ACDC_WARM_BEVEL_3D, Color(0xFF5D636C) to Color(0xFFFF7A18)),
            Triple("David Bowie", ArtisticWordmarkId.BOWIE_GEOMETRIC_STACK, Color(0xFF756C6F) to Color(0xFFFFFFFF)),
            Triple("Green Day", ArtisticWordmarkId.GREENDAY_GRUNGE_POSTER, Color(0xFF6F4D2A) to Color(0xFFFFFFFF)),
            Triple("Red Hot Chili Peppers", ArtisticWordmarkId.RHCP_CIRCULAR_EMBLEM, Color(0xFF121011) to Color(0xFFFF3A2D)),
            // 7–11: 赛博机能、液态铬与街头喷漆滴墨
            Triple("NEON PULSE 2099", ArtisticWordmarkId.CYBER_GLITCH_SPLIT, Color(0xFF110D24) to Color(0xFF28F0FF)),
            Triple("CYBER DRIVE", ArtisticWordmarkId.CYBER_NEON_TUBE, Color(0xFF150924) to Color(0xFFFF3BC9)),
            Triple("TERMINAL 09", ArtisticWordmarkId.CYBER_HUD_TERMINAL, Color(0xFF0B1821) to Color(0xFF47FF9C)),
            Triple("OUTRUN 1984", ArtisticWordmarkId.SYNTHWAVE_CHROME, Color(0xFF1D1030) to Color(0xFFFF66C4)),
            Triple("STREET NOISE", ArtisticWordmarkId.CHROME_LIQUID_METAL, Color(0xFF121A20) to Color(0xFF47F5B8)),
            // 12–15: 波浪丝带、装饰艺术鎏金缎带、巴洛克烫金与波普半调网点版画
            Triple("Solar Wave", ArtisticWordmarkId.VOGUE_HAIRLINE_SERIF, Color(0xFF243B55) to Color(0xFF7BE8FF)),
            Triple("Velvet Echoes", ArtisticWordmarkId.EDITORIAL_DROP_CAP, Color(0xFF231F2B) to Color(0xFFF6DC9A)),
            Triple("NOCTURNE OP.9", ArtisticWordmarkId.BAROQUE_GOLD_LEAF, Color(0xFF171412) to Color(0xFFF2C85B)),
            Triple("RISO POP", ArtisticWordmarkId.REGAL_WIDE_SERIF, Color(0xFF1F2B3D) to Color(0xFFFF5252)),
            // 16–21: 热敏小票、折纸切割、瑞士网格、光轨透视、巨石线框与撕纸拼贴
            Triple("TRACK 08", ArtisticWordmarkId.OBSIDIAN_CARVED_EMBOSS, Color(0xFF191C22) to Color(0xFFF3EFE6)),
            Triple("FOLD FORM", ArtisticWordmarkId.ULTRA_THIN_MODERN, Color(0xFF242D38) to Color(0xFFFFFFFF)),
            Triple("DAFT PUNK", ArtisticWordmarkId.SWISS_ASYMMETRIC_GRID, Color(0xFF2B2433) to Color(0xFFFFFFFF)),
            Triple("dua lipa", ArtisticWordmarkId.KINETIC_SLANT_GROTESK, Color(0xFF163D57) to Color(0xFF7CE8FF)),
            Triple("RADIOHEAD", ArtisticWordmarkId.MINIMAL_MONOLITH_CAPS, Color(0xFF20252C) to Color(0xFFFFFFFF)),
            Triple("SEX PISTOLS", ArtisticWordmarkId.PUNK_CUTOUT_RANSOM, Color(0xFF4D2B24) to Color(0xFFF4EFE6)),
            // 22–25: 古典黑胶弧、35mm 双曝光、模拟磁带与黑红反白笔刷
            Triple("LUNA ARCHIVE", ArtisticWordmarkId.VINYL_ARC_CREST, Color(0xFF2A2320) to Color(0xFFE6C88C)),
            Triple("Midnight Film", ArtisticWordmarkId.VINTAGE_FILM_35MM, Color(0xFF34241D) to Color(0xFFFFB86B)),
            Triple("ANALOG TAPE 90", ArtisticWordmarkId.RETRO_CASSETTE_LABEL, Color(0xFF342B26) to Color(0xFFF2AE30)),
            Triple("BROKEN INK", ArtisticWordmarkId.INK_BRUSH_SLASH, Color(0xFF19181D) to Color(0xFFD93226)),
            // 26–30: 东方五重独立美学（竖排毛笔印 / 鎏金微弧雕版 / 水墨圆相飞白 / 霓虹机甲立体招牌 / 朱砂田字石印）
            Triple("山海经", ArtisticWordmarkId.CJK_VERTICAL_SEAL, Color(0xFF22292E) to Color(0xFFD63B2F)),
            Triple("青花瓷", ArtisticWordmarkId.CJK_CALLIGRAPHY_SONG, Color(0xFF1A2F44) to Color(0xFFE7C87E)),
            Triple("夜半星河", ArtisticWordmarkId.CJK_STAGGERED_POETIC, Color(0xFF1A2230) to Color(0xFFF0D49B)),
            Triple("东京夜航", ArtisticWordmarkId.CJK_NEON_TOKYOPOP, Color(0xFF100C21) to Color(0xFF1BF2FF)),
            Triple("银翼杀手", ArtisticWordmarkId.CJK_RETRO_WOODBLOCK, Color(0xFF211B18) to Color(0xFFC93026)),
            // 31–40: 新增 10 套高辨识度独立主题风格
            Triple("CRIMSON", ArtisticWordmarkId.BLOOD_DRIP_HORROR, Color(0xFF18080C) to Color(0xFFFF2438)),
            Triple("QUANTUM", ArtisticWordmarkId.TECH_PARTICLE_DISSOLVE, Color(0xFF0A1424) to Color(0xFF28F0FF)),
            Triple("MERCURY", ArtisticWordmarkId.MOLTEN_LIQUID_BLOB, Color(0xFF151929) to Color(0xFF9CEEFF)),
            Triple("POW! POP", ArtisticWordmarkId.COMIC_POP_ACTION, Color(0xFF1F2A56) to Color(0xFFFFE633)),
            Triple("Wildflower", ArtisticWordmarkId.BOTANICAL_LEAF_VINE, Color(0xFF12281C) to Color(0xFF9DF073)),
            Triple("GLACIER", ArtisticWordmarkId.FROST_ICE_CRYSTAL, Color(0xFF0D2238) to Color(0xFFB8F0FF)),
            Triple("INFERNO", ArtisticWordmarkId.INFERNO_EMBER_FLAME, Color(0xFF1E0B08) to Color(0xFFFF7400)),
            Triple("ARCADE 88", ArtisticWordmarkId.RETRO_8BIT_ARCADE, Color(0xFF140D2B) to Color(0xFF47F5FF)),
            Triple("STREET POP", ArtisticWordmarkId.GRAFFITI_BUBBLE_STICKER, Color(0xFF231838) to Color(0xFFFF4D94)),
            Triple("PRISM FOIL", ArtisticWordmarkId.HOLOGRAPHIC_PRISM_FOIL, Color(0xFF181A28) to Color(0xFF8EF4FF)),
            Triple("STARDUST", ArtisticWordmarkId.TECH_STIPPLE_NOISE, Color(0xFF0A1622) to Color(0xFF47F5D8)),
        )

        // 校验 41 套全集无一遗漏
        assertEquals(ARTISTIC_WORDMARK_CATALOG.map { it.id }.toSet(), showcase.map { it.second }.toSet())

        val probeBmp = Bitmap.createBitmap(480, 180, Bitmap.Config.ARGB_8888)
        val probeCanvas = Canvas(probeBmp)
        for ((title, id, colors) in showcase) {
            probeBmp.eraseColor(0)
            val spec = wordmarkSpecOf(id)
            val analysis = analyzeCoverPixels(makeCoverPixels { _, _ -> colors.first }, 24, 24, id.name, false)
            val plan = resolveArtisticWordmark(title, id.name, DetailEntityKind.ARTIST, analysis).copy(template = spec)
            val palette = WordmarkRenderPalette(
                primaryInk = Color(0xF6FFFFFF),
                secondaryInk = Color(0xCCD8DDE8),
                accentColor = colors.second,
                canvasBackdrop = colors.first,
                isBrightBackdrop = false,
                accentLinked = spec.linkage != AccentLinkagePolicy.RESTRAINED_NEUTRAL,
            )
            drawArtisticWordmarkToNativeCanvas(probeCanvas, 480f, 180f, title, plan, palette, density)
            val tight = renderTightWordmark(480, title, plan, palette, density)
            val row = IntArray(tight.width)
            fun hasInk(y: Int): Boolean {
                tight.getPixels(row, 0, row.size, 0, y, row.size, 1)
                return row.any { it ushr 24 > 16 }
            }
            assertFalse("$id 下缘缺少保护区", hasInk(tight.height - 1))
            assertTrue("$id 下缘留白过多", (tight.height - 6 until tight.height).any(::hasInk))
            tight.recycle()
            val pixels = IntArray(480 * 180)
            probeBmp.getPixels(pixels, 0, 480, 0, 0, 480, 180)
            assertTrue("$id 未渲染出可见字形", pixels.count { it ushr 24 > 64 } > 120)
        }

        val exportDir = (System.getProperty("coda.renderGalleryDir") ?: System.getenv("CODA_RENDER_GALLERY_DIR"))?.trim().orEmpty()
        if (exportDir.isNotEmpty()) {
            val dir = File(exportDir)
            // 1. 重做 5 套 (#12/#13/#27/#28/#29) + 新增 11 套 (#31-#41) 共 16 套高清特写样张（4x4）
            val closeup16 = listOf(
                12 to showcase[11],
                13 to showcase[12],
                27 to showcase[26],
                28 to showcase[27],
                29 to showcase[28],
            ) + (31..41).map { num -> num to showcase[num - 1] }
            val closeupFile = File(dir, "detail_redesign_41_closeup.png")
            renderNumberedGalleryPng(closeup16, closeupFile, cols = 4)

            // 2. 全量 41 套两张高清总览大图（sheet1: #01-#20, sheet2: #21-#41）
            val sheet1 = File(dir, "detail_gallery_41_sheet1_01_20.png")
            val sheet2 = File(dir, "detail_gallery_41_sheet2_21_41.png")
            renderNumberedGalleryPng((1..20).map { it to showcase[it - 1] }, sheet1, cols = 4)
            renderNumberedGalleryPng((21..41).map { it to showcase[it - 1] }, sheet2, cols = 3)
            renderParticlePrint(File(dir, "detail_41_stipple_hd.png"), compare = false)
            renderParticlePrint(File(dir, "detail_32_vs_41_hd.png"), compare = true)

            assertTrue(closeupFile.exists() && closeupFile.length() > 20_000L)
            assertTrue(sheet1.exists() && sheet1.length() > 20_000L)
            assertTrue(sheet2.exists() && sheet2.length() > 20_000L)
        }
    }

    private fun renderParticlePrint(file: File, compare: Boolean) {
        val bitmap = Bitmap.createBitmap(2048, 1152, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val background = Color(0xFF091524)
        val accent = Color(0xFF53F7DB)
        val palette = WordmarkRenderPalette(Color.White, Color.LightGray, accent, background, false, true)
        val cover = analyzeCoverPixels(makeCoverPixels { _, _ -> background }, 24, 24, "dust", false)
        canvas.drawColor(background.toArgb())
        val labels = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            typeface = ArtisticWordmarkFonts.resolve(dev.codaomni.android.ui.screens.WordmarkGlyphStyle.HEAVY_POSTER, "科技")
            color = accent.toArgb()
            textSize = 36f
            letterSpacing = .1f
        }
        val rule = Paint().apply { color = accent.copy(alpha = .22f).toArgb() }
        canvas.drawLine(92f, 576f, 1956f, 576f, rule)
        for (i in 0..1) {
            val dissolve = compare && i == 0
            val title = if (compare) "QUANTUM" else if (i == 0) "STARDUST" else "星尘信号"
            val spec = wordmarkSpecOf(
                if (dissolve) ArtisticWordmarkId.TECH_PARTICLE_DISSOLVE else ArtisticWordmarkId.TECH_STIPPLE_NOISE,
            )
            val plan = resolveArtisticWordmark(title, "dust", DetailEntityKind.ALBUM, cover)
                .copy(template = spec, accentLinked = true)
            canvas.save()
            canvas.translate(92f, i * 576f)
            val number = if (dissolve) "32" else "41"
            canvas.drawText("#$number    ${spec.displayName}", 0f, 90f, labels)
            canvas.translate(0f, 103f)
            drawArtisticWordmarkToNativeCanvas(canvas, 1864f, 430f, title, plan, palette, 5f)
            canvas.restore()
        }
        FileOutputStream(file).use { assertTrue(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
        assertTrue(file.length() > 100_000)
    }

    private fun renderNumberedGalleryPng(
        samples: List<Pair<Int, Triple<String, ArtisticWordmarkId, Pair<Color, Color>>>>,
        outFile: File,
        cols: Int = 3,
    ) {
        val rows = (samples.size + cols - 1) / cols
        val cardW = 420
        val cardH = 340
        val gap = 22
        val pad = 30
        val sheetW = pad * 2 + cols * cardW + (cols - 1) * gap
        val sheetH = pad * 2 + rows * cardH + (rows - 1) * gap

        val bmp = Bitmap.createBitmap(sheetW, sheetH, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        canvas.drawColor(Color(0xFF0A0C10).toArgb())

        val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textSize = 19f
            color = Color(0xDEFFFFFF).toArgb()
        }
        val tagPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textSize = 15f
            color = Color(0xAAFFFFFF).toArgb()
        }

        samples.forEachIndexed { idx, (displayNum, item) ->
            val (title, templateId, colors) = item
            val col = idx % cols
            val row = idx / cols
            val left = (pad + col * (cardW + gap)).toFloat()
            val top = (pad + row * (cardH + gap)).toFloat()
            val (backdrop, accent) = colors
            val spec = wordmarkSpecOf(templateId)
            val linked = spec.linkage != AccentLinkagePolicy.RESTRAINED_NEUTRAL
            val num = displayNum.toString().padStart(2, '0')

            canvas.save()
            canvas.translate(left, top)
            val cardRect = RectF(0f, 0f, cardW.toFloat(), cardH.toFloat())
            val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                shader = LinearGradient(
                    0f, 0f, 0f, cardH.toFloat(),
                    intArrayOf(backdrop.copy(alpha = 0.88f).toArgb(), backdrop.toArgb(), Color(0xFF0C0E14).toArgb()),
                    floatArrayOf(0f, 0.66f, 1f),
                    Shader.TileMode.CLAMP,
                )
            }
            canvas.drawRoundRect(cardRect, 24f, 24f, bgPaint)

            canvas.drawText("#$num  ${spec.displayName}", 22f, 36f, labelPaint)
            val badge = if (linked) "● 点缀联动" else "○ 克制纯白键"
            tagPaint.color = (if (linked) accent else Color(0x99FFFFFF)).toArgb()
            canvas.drawText(badge, 22f, 60f, tagPaint)

            val analysis = analyzeCoverPixels(makeCoverPixels { _, _ -> backdrop }, 24, 24, templateId.name, false)
            val plan = resolveArtisticWordmark(title, templateId.name, DetailEntityKind.ARTIST, analysis)
                .copy(template = spec, accentLinked = linked)
            val palette = WordmarkRenderPalette(
                primaryInk = Color(0xF6FFFFFF),
                secondaryInk = Color(0xCCD8DDE8),
                accentColor = accent,
                canvasBackdrop = backdrop,
                isBrightBackdrop = false,
                accentLinked = linked,
            )
            canvas.save()
            canvas.translate(14f, 80f)
            drawArtisticWordmarkToNativeCanvas(canvas, (cardW - 28).toFloat(), 150f, title, plan, palette, 1.75f)
            canvas.restore()

            val orbY = 282f
            val cx = cardW * 0.5f
            val glassPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color(0x40FFFFFF).toArgb() }
            val sideIconColor = (if (linked) accent else Color(0xF0FFFFFF)).toArgb()
            val sideIconPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = sideIconColor
                textSize = 22f
                textAlign = Paint.Align.CENTER
                isFakeBoldText = true
            }
            canvas.drawCircle(cx - 76f, orbY, 22f, glassPaint)
            canvas.drawText("i", cx - 76f, orbY + 8f, sideIconPaint)
            canvas.drawCircle(cx + 76f, orbY, 22f, glassPaint)
            canvas.drawText("★", cx + 76f, orbY + 8f, sideIconPaint)

            val playBgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = (if (linked) accent else Color(0xFAFFFFFF)).toArgb()
            }
            val playFgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = Color(0xFF14161D).toArgb()
                textSize = 26f
                textAlign = Paint.Align.CENTER
            }
            canvas.drawCircle(cx, orbY, 33f, playBgPaint)
            canvas.drawText("▶", cx + 2f, orbY + 10f, playFgPaint)

            canvas.restore()
        }

        outFile.parentFile?.mkdirs()
        FileOutputStream(outFile).use { out ->
            bmp.compress(Bitmap.CompressFormat.PNG, 95, out)
        }
    }
}
