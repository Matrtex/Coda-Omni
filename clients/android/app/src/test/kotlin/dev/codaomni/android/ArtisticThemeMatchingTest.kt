// 验证标题两阶段选择、保护票、图像质量、时间边界与配色约束。
package dev.codaomni.android

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import dev.codaomni.android.ui.screens.*
import dev.codaomni.android.ui.screens.ArtisticWordmarkId.*
import dev.codaomni.android.ui.screens.DetailEntityKind.*
import dev.codaomni.shared.DetailMusicInfo
import dev.codaomni.shared.musicReleaseYear
import org.junit.Assert.*
import org.junit.Test

class ArtisticThemeMatchingTest {
    private val grid = IntArray(576) { if (it < 288) 0xffeeeeee.toInt() else 0xff121212.toInt() }
    private fun cover(px: IntArray = grid, d: Int = 320) = analyzeCoverPixels(px, 24, 24, false, d)
    private val input = ArtisticThemeContext("Mira", "demo", ARTIST, cover(), CoverOrigin.ARTIST)
    private val slot = WordmarkSlot(320, 96, 1f, 1f)
    private fun reject(context: ArtisticThemeContext, area: WordmarkSlot = slot): Reject {
        val decision = resolveArtisticWordmark(context, area, Color.Black) { _, _, _, _, _ -> error("不应进入绘制") }
        return (decision as TitleDecision.Plain).reason
    }

    @Test
    fun exactRosterAndRisk() {
        val ids = ArtisticWordmarkId.entries
        assertEquals(listOf(1,2,3,4,5,6,7,10,11,17,18,19,20,21,23,24,32,33,36,37,38,40,41), ids.map { it.number })
        assertEquals(listOf(5, 10), ids.filter { it.tier == Tier.A }.map { it.number })
        assertEquals(listOf(1,2,3,17,18,19,20,32,33,36,37,38,41), ids.filter { it.tier == Tier.C }.map { it.number })
        assertTrue(ids.all { it.displayName.isNotEmpty() && it.anchors.isNotEmpty() })
    }

    @Test
    fun noRouteOrSeedCanBypassTheFunnel() {
        assertTrue(input.cover.usable)
        assertNull(input.cover.accentHue)
        assertEquals(Reject.USER_OFF, reject(input.copy(enabled = false)))
        val strong = input.copy(music = DetailMusicInfo(genres = listOf("indie")))
        repeat(1000) { key ->
            assertEquals(Reject.WEAK_EVIDENCE, reject(input.copy(entityKey = "demo:$key")))
            for (kind in listOf(ALBUM, PLAYLIST)) {
                assertEquals(Reject.PAGE_DISABLED, reject(strong.copy(entityKey = "$key", kind = kind)))
                assertEquals(Reject.PAGE_DISABLED, reject(input.copy(title = "选择失忆（男声吉他）", kind = kind)))
            }
        }
        assertEquals(Reject.NO_SPACE, reject(strong, slot.copy(height = 20)))
    }

    @Test
    fun onlyTrustedAndDetailedCoverQualifies() {
        for (origin in CoverOrigin.entries - CoverOrigin.ARTIST) {
            assertEquals(Reject.COVER_ABSENT, reject(input.copy(origin = origin)))
        }
        val missing = analyzeCoverMood(null, false)
        assertEquals(Reject.COVER_ABSENT, reject(input.copy(cover = missing)))
        assertFalse(cover(IntArray(576)).usable)
        val low = listOf(cover(d = 96), cover(IntArray(576) { 0xff999999.toInt() }),
            cover(grid.copyOf().also { it.fill(0, 0, 61) }), cover().copy(quality = .6499f))
        low.forEach { assertEquals(Reject.COVER_LOW_QUALITY, reject(input.copy(cover = it))) }
        assertEquals(1f, cover().quality, .0001f)
    }

    @Test
    fun noScriptGuessingOrNameTruncation() {
        for (title in listOf("阳光彩虹小白马(Jersey Club Remix)", "夜光 City", "东京の夜", "김", "𠮷", "🧑‍🎤",
            "Billy (Live)", "Ada feat. Tom", "Alpha(B", "B((x))", "e".repeat(19), "1234", "αβ")) {
            assertNotNull(title, analyzeTitleText(title).error)
        }
        assertEquals(analyzeTitleText("Café"), analyzeTitleText("Cafe\u0301"))
        assertNull(analyzeTitleText("Straße").display(NIRVANA_TALL_SERIF))
        assertEquals("AC/DC", analyzeTitleText("AC/DC").display(ACDC_WARM_BEVEL_3D))
        assertEquals(2020, musicReleaseYear("20200901"))
        assertEquals(2001, musicReleaseYear("2001-01-01"))
    }

    @Test
    fun brightSkyAndCastleKeepNaturalChineseTitle() {
        val sky = cover(IntArray(576) { Color(if (it < 350) 0xFF8AC7ED else 0xFFF8E1BB).toArgb() })
        assertTrue(sky.usable)
        val tone = baseTone(sky, true)
        assertTrue(tone.canvasTop.blue > tone.canvasTop.red)
        assertTrue(computeContrastRatio(tone.canvasTop, tone.contrast.inkPrimary) >= 4.5f)
        assertEquals(Reject.UNSUPPORTED_SCRIPT, reject(input.copy(title = "周杰伦", cover = sky,
            music = DetailMusicInfo(genres = listOf("流行", "国风")))))
    }

    @Test
    fun strongEvidenceMustReferToSameThemeAndSurviveVeto() {
        val metal = input.copy(title = "Iron Bay", music = DetailMusicInfo(genres = listOf("heavy metal")),
            description = "Iron Bay is a heavy metal band")
        assertNotNull(ArtistEvidence(metal).strength(ACDC_WARM_BEVEL_3D))
        assertNull(ArtistEvidence(metal).strength(INFERNO_EMBER_FLAME))
        for (text in listOf("", "heavy metal", "not a heavy metal act", "a hard rock band", "a heavy metal tribute band")) {
            assertNull(ArtistEvidence(metal.copy(description = text)).strength(ACDC_WARM_BEVEL_3D))
        }
        val fire = metal.copy(music = DetailMusicInfo(genres = listOf("hard rock", "火焰主题")), description = "以火焰主题为主")
        assertNotNull(ArtistEvidence(fire).strength(INFERNO_EMBER_FLAME))
        for (conflict in listOf("民谣", "抒情", "acoustic", "男声吉他", "国风", "木吉他")) {
            val shielded = ArtistEvidence(fire.copy(titles = listOf(conflict)))
            assertTrue(ArtisticWordmarkId.entries.filter { it.tier == Tier.C }.all { shielded.strength(it) == null })
        }
        assertNull(ArtistEvidence(fire.copy(complete = false)).strength(INFERNO_EMBER_FLAME))
        assertNull(ArtistEvidence(fire.copy(music = DetailMusicInfo(tags = fire.music.genres))).strength(INFERNO_EMBER_FLAME))
    }

    @Test
    fun trackDenominatorAndIndependentSignalsAreEnforced() {
        val tracks = (1..5).associate { "$it" to if (it < 4) listOf("chiptune") else emptyList() }
        val tags = DetailMusicInfo(genres = listOf("chiptune"), trackGenres = tracks)
        fun eligible(music: DetailMusicInfo) = ArtistEvidence(input.copy(music = music)).strength(RETRO_8BIT_ARCADE)
        assertNotNull(eligible(tags))
        assertNull(eligible(tags.copy(trackGenres = tracks - "1")))
        assertNull(eligible(tags.copy(trackGenres = tracks + ("1" to emptyList()))))
        assertNull(eligible(tags.copy(genres = listOf("Club", "POP", "retro", "notchiptune"))))
        assertNull(eligible(tags.copy(trackGenres = tracks + (6..8).associate { "$it" to emptyList() })))
    }

    @Test
    fun eachHighRiskThemeNeedsItsOwnDirectAndIndependentVotes() {
        for (id in ArtisticWordmarkId.entries.filter { it.tier == Tier.C }) {
            val primary = id.anchors.first().terms.first()
            val genres = listOfNotNull(primary, id.context.firstOrNull()?.terms?.first())
            val tracks = (1..5).associate { "$it" to listOf(primary) }
            val music = DetailMusicInfo(genres = genres, trackGenres = tracks)
            assertNotNull(id.name, ArtistEvidence(input.copy(music = music)).strength(id))
            assertNull(id.name, ArtistEvidence(input.copy(music = music.copy(trackGenres = emptyMap()))).strength(id))
            assertNull(id.name, ArtistEvidence(input.copy(music = music.copy(genres = emptyList()))).strength(id))
            assertNull(id.name, ArtistEvidence(input.copy(music = music, description = "并非$primary")).strength(id))
            assertNull(id.name, ArtistEvidence(input.copy(music = music.copy(tags = listOf("folk")))).strength(id))
        }
    }

    @Test
    fun exactScoresAndLayerMargins() {
        val cyber = input.copy(music = DetailMusicInfo(genres = listOf("glitch", "electronic")),
            description = "Neon Arc is a glitch duo")
        val s = checkNotNull(ArtistEvidence(cyber).strength(CYBER_GLITCH_SPLIT))
        assertNull(ArtistEvidence(cyber.copy(music = DetailMusicInfo(genres = listOf("glitch")))).strength(CYBER_GLITCH_SPLIT))
        val c = Ranked(CYBER_GLITCH_SPLIT, score(s, .86, .90, .90f))
        assertEquals(9300, c.score)
        val a = Ranked(NIRVANA_TALL_SERIF, 8600)
        assertEquals(c.id, winner(listOf(a, c)))
        assertEquals(a.id, winner(listOf(c, a.copy(score = 9100))))
        assertNull(winner(listOf(c, Ranked(CYBER_NEON_TUBE, 9100))))
        assertEquals(a.id, winner(listOf(Ranked(VOGUE_HAIRLINE_SERIF, 8899), a)))
        assertEquals(VOGUE_HAIRLINE_SERIF, winner(listOf(a, Ranked(VOGUE_HAIRLINE_SERIF, 8900))))
        assertEquals(a.id, winner(listOf(Ranked(BOWIE_GEOMETRIC_STACK, 8600), a)))
    }

    @Test
    fun hueAndContrastUseFinalTokens() {
        assertEquals(2f, circularHueDistance(359f, 1f), 0f)
        assertEquals(21f, computeContrastRatio(Color.White, Color.Black), .0001f)
        val dark = Color(0xFF18171B)
        assertEquals(Color.White, posterColors(InkMode.RED, dark, 281f).button)
        assertEquals(Color.White, posterColors(InkMode.RED, dark, 26f).button)
        val close = posterColors(InkMode.RED, dark, 11f)
        assertEquals(close.ink, close.button)
        for (bg in listOf(Color.White, Color.Gray, dark, Color.Black)) for (mode in InkMode.entries) {
            val palette = posterColors(mode, bg, 281f)
            assertTrue(computeContrastRatio(palette.ink, bg) >= 3f)
            assertTrue(computeContrastRatio(palette.button, bg) >= 3f)
            assertTrue(computeContrastRatio(neutralOn(palette.button), palette.button) >= 4.5f)
        }
    }

    @Test
    fun lateResultsNeverOverwriteAnEntry() {
        val tone = baseTone(cover(), false)
        val snapshot = LockedTitle("A", tone, TitleDecision.Plain(Reject.WEAK_EVIDENCE))
        for (time in 449L..451L) {
            val a = ArtistTitleEntry(0)
            val b = ArtistTitleEntry(0)
            a.commit(time, snapshot)
            a.commit(600, snapshot.copy(title = "B"))
            assertEquals("A", a.locked?.title)
            assertNull(b.locked)
            assertEquals(if (time == 449L) Reject.WEAK_EVIDENCE else Reject.TIMEOUT,
                (a.locked?.decision as TitleDecision.Plain).reason)
        }
    }
}
