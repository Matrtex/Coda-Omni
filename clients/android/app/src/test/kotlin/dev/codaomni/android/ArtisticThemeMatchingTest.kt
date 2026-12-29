// 验证真实页面模型到主题决策的全链路，覆盖跨语种、冲突证据、缺图与分页稳定性。
package dev.codaomni.android

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.screens.*
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import dev.codaomni.android.ui.screens.DetailEntityKind.*
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.DetailMusicInfo
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import org.junit.Assert.*
import org.junit.Test

class ArtisticThemeMatchingTest {
    private fun cover(top: Long, bottom: Long) = analyzeCoverPixels(
        IntArray(576) { Color(if (it < 288) top else bottom).toArgb() }, 24, 24, "cover", false,
    )

    private val mono = cover(0xFFEEEEEE, 0xFF121212)
    private val cyan = cover(0xFF1389CC, 0xFF120928)
    private val jade = cover(0xFFA5C59B, 0xFF214128)
    private val warm = cover(0xFFC79A66, 0xFF503720)
    private val ice = cover(0xFFC3E6FF, 0xFF4489AD)

    private fun expect(context: ArtisticThemeContext, vararg ids: ArtisticWordmarkId) {
        val plan = resolveArtisticWordmark(context)
        val scores = scoreArtisticThemes(context).sortedByDescending { it.total }
        val top = scores.take(3).joinToString { "${it.template.id} ${it.total}" }
        assertTrue("${context.title} 命中 ${plan.template.id}，前三名 $top", plan.template.id in ids)
        assertTrue(scores.first().total - scores.single { it.template == plan.template }.total <= 8.5f)
        assertEquals(plan, resolveArtisticWordmark(context.copy()))
    }

    @Test
    fun profilesCoverEveryRenderableTemplateAndEveryMood() {
        assertEquals(41, THEME_PROFILES.size)
        assertEquals(ARTISTIC_WORDMARK_CATALOG.map { it.id }.toSet(), THEME_PROFILES.keys)
        assertEquals(CoverVisualMood.entries.toSet(), ARTISTIC_WORDMARK_CATALOG.flatMap { it.preferredMoods }.toSet())
        assertTrue(THEME_PROFILES.values.all { it.era.weights.size == ReleaseEra.entries.size })
        val eligible = listOf("Frost", "Another Day", "雪夜", "山海星河", "夜光 City").flatMap { title ->
            scoreArtisticThemes(ArtisticThemeContext(title, "id", ARTIST, mono)).map { it.template.id }
        }.toSet()
        assertEquals(THEME_PROFILES.keys, eligible)
    }

    @Test
    fun sameIdentityAndCoverRespondToDistinctPageEvidence() {
        val base = ArtisticThemeContext("无界", "a:102", ALBUM, mono)
        val cases = listOf(
            "暗黑恐怖，血腥与吸血鬼的噩梦" to BLOOD_DRIP_HORROR,
            "科幻数字噪点，颗粒与星尘组成点云" to TECH_STIPPLE_NOISE,
            "青花瓷器的釉色与汝窑釉裂" to CJK_CALLIGRAPHY_SONG,
            "水墨、禅意、山水与古琴" to CJK_STAGGERED_POETIC,
            "森林里的自然之声，草木与溪流" to BOTANICAL_LEAF_VINE,
            "美漫二次元，漫画与波普" to COMIC_POP_ACTION,
            "复古街机，8-bit 像素与红白机" to RETRO_8BIT_ARCADE,
            "冬日冰雪与霜" to FROST_ICE_CRYSTAL,
            "古典交响乐，巴洛克协奏曲" to BAROQUE_GOLD_LEAF,
            "炽热摇滚，烈焰与余烬" to INFERNO_EMBER_FLAME,
            "迷幻熔融与液态水银" to MOLTEN_LIQUID_BLOB,
            "爵士乐与老电影的 35mm 胶片" to VINTAGE_FILM_35MM,
        )
        for ((description, expected) in cases) {
            expect(base.copy(page = ArtisticPageMetadata(description = description)), expected)
        }
    }

    @Test
    fun artistUsesBiographyAliasesHotSongsAndReleaseDistribution() {
        val artist = ArtistDetailModel(
            "170", "demo", "Korn", listOf("KoЯn"), briefDesc = "Alternative metal, dark industrial rock.",
            musicSize = 271, albumSize = 17,
            hotSongs = listOf(SongModel("1", title = "Freak on a Leash", albumName = "Follow the Leader")),
            albums = listOf("1994", "1998-08-18", "2002", "2019").mapIndexed { i, date ->
                AlbumItemModel("$i", name = "LP $i", publishDate = date)
            },
        )
        val metadata = artistThemeMetadata(artist)
        assertEquals(271, metadata.trackCount)
        assertEquals(17, metadata.albumCount)
        assertTrue("KoЯn" in metadata.artists)
        assertTrue("Follow the Leader" in metadata.albumNames)
        assertEquals(listOf("Freak on a Leash"), metadata.songTitles)
        val context = ArtisticThemeContext(artist.name, artist.id, ARTIST, mono, metadata)
        assertEquals(.5f, context.eraDistribution.getValue(ReleaseEra.NINETIES), .001f)
        assertEquals(.25f, context.eraDistribution.getValue(ReleaseEra.MILLENNIUM), .001f)
        expect(context, KORN_SCRATCH_DARK, ACDC_WARM_BEVEL_3D)
        expect(context.copy(title = "Unknown"), KORN_SCRATCH_DARK, ACDC_WARM_BEVEL_3D)
    }

    @Test
    fun electronicAlbumRetainsSubtitleLabelAndItsOwnReleaseDate() {
        val album = AlbumDetailModel(
            "a", "demo", "Discovery", "Daft Punk", publishDate = "2001-03-12", company = "Virgin",
            description = "Electronic dance music with neon synth and house textures.",
            tracks = listOf(SongModel("1", title = "Digital Love")),
            music = DetailMusicInfo(listOf("Electronic", "House"), "Club edition", releaseYears = listOf(2024)),
        )
        val metadata = albumThemeMetadata(album, album.artistName, "French touch", 14)
        assertEquals(listOf(2001), metadata.releaseYears)
        assertTrue(metadata.subtitle.contains("Virgin") && metadata.subtitle.contains("Club edition"))
        assertTrue("Daft Punk" in metadata.artists)
        assertEquals(14, metadata.trackCount)
        val context = ArtisticThemeContext(album.name, album.id, ALBUM, cyan, metadata)
        expect(context, CYBER_NEON_TUBE, CYBER_GLITCH_SPLIT)
        val tone = buildTonePaletteFromAnalysis(cyan, album.id, album.name, ALBUM, false, metadata)
        assertNull(tone.wordmarkPlan)
        assertFalse(tone.accentLinked)
        assertNotEquals(tone.accentColor, tone.primaryButtonBg)
        assertEquals(tone.contrast.inkPrimary, tone.sideOrbIconTint)
    }

    @Test
    fun playlistMergesDescriptionGroupTrackTagsAndDecades() {
        val playlist = PlaylistItemModel(
            "p", sourceName = "本地", name = "放学以后", copywriter = "怀旧的磁带与卡带随身听",
            groupName = "复古", trackCount = 90,
            music = DetailMusicInfo(trackTags = listOf("Synthpop"), releaseYears = listOf(1982, 1988)),
        )
        val songs = listOf(
            SongModel("1", title = "Side A", artistText = "One"),
            SongModel("2", title = "Side B", artistText = "Two", albumName = "Analog Tape"),
        )
        val metadata = playlistThemeMetadata(playlist, songs)
        assertEquals(listOf("One", "Two"), metadata.artists)
        assertEquals(listOf("Synthpop"), metadata.trackTags)
        assertEquals(90, metadata.trackCount)
        val context = ArtisticThemeContext(playlist.name, playlist.playlistKey, PLAYLIST, warm, metadata)
        assertEquals(mapOf(ReleaseEra.EIGHTIES to 1f), context.eraDistribution)
        assertTrue(ThemeSignal.RETRO in context.semantics)
        expect(context, RETRO_CASSETTE_LABEL)
    }

    @Test
    fun sparseAndMultilingualPagesStillUseRelevantSignalSources() {
        val base = ArtisticThemeContext("白日梦", "p", PLAYLIST, jade)
        expect(base.copy(page = ArtisticPageMetadata(tags = listOf("古风", "国风", "琵琶"))), CJK_VERTICAL_SEAL)
        expect(base.copy(page = ArtisticPageMetadata(songTitles = listOf("Forest", "Woodland", "Wildflower"))), BOTANICAL_LEAF_VINE)
        expect(base.copy(title = "첫눈", cover = ice, page = ArtisticPageMetadata(albumNames = listOf("겨울", "눈꽃"))), FROST_ICE_CRYSTAL)
        expect(base.copy(title = "アニメ夜行", page = ArtisticPageMetadata(subtitle = "漫画与二次元")), COMIC_POP_ACTION)
        expect(base.copy(title = "City Break", cover = cyan, page = ArtisticPageMetadata(trackTags = listOf("Cyberpunk", "Glitch"))), CYBER_GLITCH_SPLIT)
        expect(base.copy(title = "Fragments", cover = cyan, page = ArtisticPageMetadata(description = "Quantum decay, dissolve and disintegration")), TECH_PARTICLE_DISSOLVE)
        expect(base.copy(title = "Stardust", cover = cyan, page = ArtisticPageMetadata(description = "Digital granular noise")), TECH_STIPPLE_NOISE)
        expect(base.copy(title = "Royal Suite", cover = warm, page = ArtisticPageMetadata(description = "Couture, luxury, gold, velvet")), EDITORIAL_DROP_CAP)
    }

    @Test
    fun languageEligibilityAndWordBoundariesAreEnforced() {
        assertEquals(TitleLanguage.CHINESE, analyzeTitleText("冬日").language)
        assertEquals(TitleLanguage.JAPANESE, analyzeTitleText("春の歌").language)
        assertEquals(TitleLanguage.KOREAN, analyzeTitleText("겨울").language)
        assertEquals(TitleLanguage.LATIN, analyzeTitleText("Björk").language)
        assertEquals(TitleLanguage.MIXED, analyzeTitleText("冬の夜 Neon").language)
        val text = "Rocket Spacetime Popular Noisegate Surface"
        val context = ArtisticThemeContext(text, "x", ALBUM, ice)
        assertTrue(context.semantics.isEmpty())
        assertTrue(scoreArtisticThemes(context).none { it.template.cjkFocused || it.template.id == PUNK_CUTOUT_RANSOM })
        val fullWidth = context.copy(title = "８－ＢＩＴ")
        assertTrue(ThemeSignal.ARCADE in fullWidth.semantics)
        val long = context.copy(title = "夜深人静慢慢听歌")
        assertTrue(scoreArtisticThemes(long).none { it.template.layout == WordmarkLayout.CJK_STAMP_BLOCK })
    }

    @Test
    fun explicitDecadesFallbackToTextWithoutTreatingBiographiesAsReleaseDates() {
        val context = ArtisticThemeContext(
            "80s Radio", "fm", PLAYLIST, warm,
            ArtisticPageMetadata(description = "追溯八十年代与 90’s 的声音，主理人出生于 1975 年。"),
        )
        assertEquals(mapOf(ReleaseEra.EIGHTIES to .5f, ReleaseEra.NINETIES to .5f), context.eraDistribution)
        val actual = context.copy(page = context.page.copy(releaseYears = listOf(1973, 1979, 2003, 2025)))
        assertEquals(mapOf(ReleaseEra.SEVENTIES to .5f, ReleaseEra.MILLENNIUM to .25f, ReleaseEra.MODERN to .25f), actual.eraDistribution)
        val modern = actual.copy(page = actual.page.copy(releaseYears = listOf(2025)))
        val scores = scoreArtisticThemes(context).associateBy { it.template.id }
        val updated = scoreArtisticThemes(modern).associateBy { it.template.id }
        assertTrue(scores.getValue(RETRO_CASSETTE_LABEL).era > updated.getValue(RETRO_CASSETTE_LABEL).era)
        assertTrue(scores.getValue(TECH_STIPPLE_NOISE).era < updated.getValue(TECH_STIPPLE_NOISE).era)
    }

    @Test
    fun visualComponentsUseActualContrastHalfFrameLightAndHue() {
        val gray = cover(0xFF171717, 0xFF151515)
        val dark = cover(0xFF21181C, 0xFF21181C)
        val vivid = cover(0xFF45CB59, 0xFF45CB59)
        assertEquals(CoverVisualMood.entries.toSet(), listOf(mono, cyan, warm, ice, gray, dark, vivid).map { it.mood }.toSet())
        val bands = analyzeCoverPixels(intArrayOf(-1, 0xFF000000.toInt(), -1, -1), 1, 4, "bands", false)
        assertEquals(1f, bands.portraitTopLuminance, .001f)
        assertEquals(.5f, bands.topLuminance, .001f)
        assertEquals(1f, bands.lowerLuminance, .001f)
        assertEquals(1f, bands.contrastSpread, .001f)
        val base = ArtisticThemeContext("Echo", "test", ARTIST, gray)
        assertFalse(scoreArtisticThemes(base).any { it.accentLinked })
        assertTrue(scoreArtisticThemes(base.copy(cover = mono)).any { it.accentLinked })
        fun natureFit(cover: CoverMoodAnalysis) = scoreArtisticThemes(base.copy(cover = cover))
            .single { it.template.id == BOTANICAL_LEAF_VINE }.visual
        assertTrue(natureFit(jade) > natureFit(jade.copy(dominantHue = 278f, accentHue = 278f)))
    }

    @Test
    fun fallbackAndTiesAreStableAndDistributedAcrossUnrelatedIdentities() {
        val pages = (1..160).map { ArtisticThemeContext("Echo", "artist:$it", ARTIST, mono) }
        val selected = pages.map { resolveArtisticWordmark(it).template.id }
        assertTrue("同分布覆盖过低 ${selected.toSet()}", selected.toSet().size >= 5)
        assertTrue(selected.groupingBy { it }.eachCount().values.max() < 80)
        val missing = pages.first().copy(cover = seededCoverMood("key", false))
        assertTrue(scoreArtisticThemes(missing).all { it.visual == 0f && !it.accentLinked })
        assertEquals(resolveArtisticWordmark(missing), resolveArtisticWordmark(missing.copy(cover = seededCoverMood("key", true))))
        val playlist = PlaylistItemModel("p", name = "Echo", trackCount = 500)
        val first = (1..50).map { SongModel("$it", title = "Track $it", albumName = "Only Album") }
        val later = first + SongModel("51", title = "Horror")
        assertEquals(playlistThemeMetadata(playlist, first), playlistThemeMetadata(playlist, later))
    }

    @Test
    fun albumsAndPlaylistsAlwaysUsePlainTypographyAndSeparateEditions() {
        val titles = listOf("选择失忆（男声吉他）", "阳光彩虹小白马（金坷拉）", "阳光彩虹小白马(Jersey Club Remix)", "Life Club, Vol. 17", "Korn")
        for (kind in listOf(ALBUM, PLAYLIST)) for (title in titles) {
            val tone = buildTonePaletteFromAnalysis(mono, "ink", title, kind, false, ArtisticPageMetadata(tags = listOf("民谣", "水墨")))
            assertNull(tone.wordmarkPlan)
            assertFalse(tone.accentLinked)
        }
        assertEquals("选择失忆" to "男声吉他", splitDetailTitle(titles[0]))
        assertEquals("阳光彩虹小白马" to "Jersey Club Remix", splitDetailTitle(titles[2]))
        assertEquals(titles[3] to "", splitDetailTitle(titles[3]))
    }

    @Test
    fun artistPosterRequiresCoverReadableNameAndSupportedScript() {
        val base = ArtisticThemeContext("林俊杰", "a", ARTIST, mono)
        for (name in listOf("林俊杰", "Nirvana", "Korn", "周杰伦", "夜光 City")) {
            val page = base.copy(title = name)
            val plan = requireNotNull(eligibleArtistPlan(page)) { name }
            assertTrue(plan.template.id.accepts(page))
            assertEquals(plan, eligibleArtistPlan(page.copy()))
        }
        for (name in listOf("选择失忆（男声吉他）", "阳光彩虹小白马（金坷拉）", "A very long name for an anthology", "甲、乙、丙、丁")) {
            assertNull(eligibleArtistPlan(base.copy(title = name)))
        }
        assertNull(eligibleArtistPlan(base.copy(cover = seededCoverMood("missing", false))))
        for (name in listOf("中文", "林 JJ", "アニメ夜行")) {
            val page = base.copy(title = name, page = ArtisticPageMetadata(tags = listOf("漫画", "美漫")))
            assertFalse(COMIC_POP_ACTION.accepts(page))
            assertFalse(BLOOD_DRIP_HORROR.accepts(page))
            assertTrue(eligibleArtistPlan(page)?.template?.id?.accepts(page) != false)
        }
    }

    @Test
    fun strongDecorationsNeedExplicitEvidenceAndSharePlaybackColor() {
        val base = ArtisticThemeContext("Echo", "ink", ARTIST, mono)
        val signals = mapOf(
            BLOOD_DRIP_HORROR to "恐怖 血腥 万圣节", INFERNO_EMBER_FLAME to "烈焰 余烬",
            COMIC_POP_ACTION to "漫画 美漫", RETRO_8BIT_ARCADE to "红白机 像素",
            CYBER_GLITCH_SPLIT to "赛博 故障", BOTANICAL_LEAF_VINE to "森林 自然",
        )
        for ((id, tag) in signals) {
            assertFalse(id.accepts(base))
            val page = base.copy(page = ArtisticPageMetadata(tags = listOf(tag)))
            assertTrue(id.accepts(page))
            val tone = buildTonePaletteFromAnalysis(mono, "ink", "Echo", ARTIST, false, page.page)
            assertEquals(id, tone.wordmarkPlan?.template?.id)
            val signature = id.signatureColor() ?: continue
            assertEquals(tuneAccentForBackdrop(signature, tone.canvasTop, 3.6f), tone.primaryButtonBg)
            assertEquals(tone.primaryButtonBg, tone.sideOrbIconTint)
        }
    }
}
