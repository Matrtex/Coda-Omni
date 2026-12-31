// 在原生 Compose 树里验证普通入口、异步骨架和不可逆的降级。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.screens.*
import dev.codaomni.shared.ArtistDetailModel
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w1080dp-h1440dp-mdpi")
class DetailHeroCommitTest {
    @get:Rule val rule = adaptiveComposeRule()

    @Test
    fun compactAlbumNeverOffersPosterOrMovesPlaybackWhenArtworkArrives() {
        val title = "阳光彩虹小白马（金坷垃）"
        val cover = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888).apply { eraseColor(0xffa8cdfa.toInt()) }.asImageBitmap()
        var loaded by mutableStateOf(false)
        var artistOpened = false
        rule.setContent {
            val image = cover.takeIf { loaded }
            CompositionLocalProvider(
                LocalPane provides WindowPane(855.dp, 381.dp, WindowInsets(0)), LocalMotion provides false,
            ) {
                Box(Modifier.size(855.dp, 381.dp)) {
                    CinematicDetailHero(
                        title, image, CodaSfGlyph.MusicNote, rememberDetailTonePalette(image, false),
                        canPlay = loaded, infoExpanded = false, rightOrbGlyph = CodaSfGlyph.PlaylistAdd,
                        rightOrbDescription = "加入播放队列", subtitleText = "歌手", subtitleClickable = { artistOpened = true },
                        metaLine = if (loaded) "2026 · 1 首曲目" else "",
                        onBack = {}, onToggleInfo = {}, onPlayAll = {}, onRightOrbClick = {},
                    )
                }
            }
        }
        fun play() = rule.onNodeWithContentDescription("播放全部").fetchSemanticsNode().boundsInRoot
        val first = play()
        val text = rule.onNodeWithText(title).assertIsDisplayed().fetchSemanticsNode().boundsInRoot
        assertTrue(text.toString(), text.left > 212f && text.right < 855f)
        rule.runOnIdle { loaded = true }
        assertEquals(first, play())
        assertEquals(text, rule.onNodeWithText(title).fetchSemanticsNode().boundsInRoot)
        rule.onNodeWithContentDescription("启用自动艺术字").assertDoesNotExist()
        rule.onNodeWithContentDescription("使用常规标题").assertDoesNotExist()
        rule.onNodeWithText("歌手").performClick()
        rule.runOnIdle { assertTrue(artistOpened) }
    }

    @Test
    fun missingArtistPhotoLocksOnlyAfterMetadataBarrier() {
        var ready by mutableStateOf(false)
        var title by mutableStateOf("Mira")
        val entry = ArtistTitleEntry(android.os.SystemClock.elapsedRealtime() + 5000)
        rule.setContent {
            CompositionLocalProvider(LocalMotion provides false) {
                val hero = rememberArtistHero(
                    entry, title, "source:artist", ArtistDetailModel("artist", "source", title), null,
                    ready, true, emptyList(), "", false,
                )
                ArtistDetailHeroCard(hero, false, false, false, {}, {}, {}, {})
            }
        }
        rule.onNodeWithText("Mira").assertDoesNotExist()
        rule.runOnIdle {
            assertNull(entry.locked)
            ready = true
        }
        rule.waitForIdle()
        rule.onNodeWithText("Mira").assertIsDisplayed()
        assertEquals(TitleDecision.Plain(Reject.COVER_ABSENT), entry.locked?.decision)
        rule.runOnIdle { title = "Late" }
        rule.onNodeWithText("Mira").assertIsDisplayed()
        rule.onNodeWithText("Late").assertDoesNotExist()
        rule.onNodeWithContentDescription("启用自动艺术字").assertDoesNotExist()
    }

    @Test
    fun waitingHasNoTemporaryTextAndCommitSurvivesLateUpdates() {
        val entry = ArtistTitleEntry(0L)
        val tone = baseTone(analyzeCoverMood(null, false), false)
        val slot = WordmarkSlot(320, 120, 1f, 1f)
        val renderer = WordmarkRenderer(ArtisticWordmarkFonts(RuntimeEnvironment.getApplication().assets))
        val decision = renderer.render(
            ArtisticWordmarkId.NIRVANA_TALL_SERIF, "MIRA", posterColors(InkMode.TINT, tone.canvasTop, 200f), slot, 5,
        ) as TitleDecision.Poster
        rule.setContent {
            val active = entry.locked
            val plan = (active?.decision as? TitleDecision.Poster)?.plan?.takeIf { entry.automatic && !entry.degraded }
            val hero = ArtistHero("Mira", null, tone.withPoster(plan), active == null, plan,
                if (active == null || entry.degraded) null else ({ entry.automatic = !entry.automatic }))
            CompositionLocalProvider(LocalMotion provides false) {
                ArtistDetailHeroCard(hero, true, false, false, {}, {}, {}, {})
            }
        }
        fun play() = rule.onNodeWithContentDescription("播放热门单曲").fetchSemanticsNode().boundsInRoot
        val first = play()
        rule.onNodeWithText("Mira").assertDoesNotExist()
        rule.onNodeWithContentDescription("Mira").assertExists()
        rule.onNodeWithContentDescription("使用常规标题").assertDoesNotExist()
        rule.runOnIdle {
            entry.commit(449, LockedTitle("Mira", tone, decision))
            entry.commit(451, LockedTitle("Late", tone, TitleDecision.Plain(Reject.TIMEOUT)))
        }
        assertEquals(first, play())
        rule.onNodeWithContentDescription("使用常规标题").performClick()
        rule.onNodeWithText("Mira").assertExists()
        rule.onNodeWithContentDescription("启用自动艺术字").performClick()
        rule.onNodeWithText("Mira").assertDoesNotExist()
        rule.runOnIdle {
            entry.checkSlot(slot.copy(width = 1))
            entry.checkSlot(slot)
        }
        rule.onNodeWithText("Mira").assertExists()
        rule.onNodeWithContentDescription("启用自动艺术字").assertDoesNotExist()
        assertEquals(first, play())
    }

    @Test
    fun artistHeroDissolveStopsKeepTopPortraitClearAndFeatherBottomSeamlessly() {
        assertTrue(ARTIST_HERO_CLEAR_RATIO in 0.65f..0.70f)
        val palettes = listOf(
            Color(0xFFB8BDD0) to true,
            Color(0xFF1C1E24) to false,
        )
        for ((canvasTop, topLight) in palettes) {
            val stops = heroDissolveStops(isArtist = true, canvasTop = canvasTop, topLight = topLight)
            assertEquals(0.00f, stops.first().first, 0.0001f)
            assertEquals(0f, stops.first().second.alpha, 0.0001f)
            assertEquals(ARTIST_HERO_CLEAR_RATIO, stops[1].first, 0.0001f)
            assertEquals(0f, stops[1].second.alpha, 0.0001f)

            for (i in 1 until stops.size) {
                assertTrue("stops must increase: ${stops[i - 1].first} -> ${stops[i].first}", stops[i].first > stops[i - 1].first)
                assertTrue("alpha must not decrease: ${stops[i - 1].second.alpha} -> ${stops[i].second.alpha}", stops[i].second.alpha >= stops[i - 1].second.alpha)
            }

            val featherStops = stops.filter { it.first > ARTIST_HERO_CLEAR_RATIO && it.first < 0.95f }
            assertTrue("bottom 30-35% must feather smoothly", featherStops.size >= 3)
            assertTrue(featherStops.all { it.second.alpha in 0.01f..0.99f })

            val solidStart = stops[stops.lastIndex - 1]
            assertEquals(0.95f, solidStart.first, 0.0001f)
            assertEquals(canvasTop, solidStart.second)
            assertEquals(1.00f, stops.last().first, 0.0001f)
            assertEquals(canvasTop, stops.last().second)
        }

        val albumStops = heroDissolveStops(isArtist = false, canvasTop = Color(0xFF202430), topLight = false)
        assertEquals(0.44f, albumStops[2].first, 0.0001f)
        assertEquals(0f, albumStops[2].second.alpha, 0.0001f)
        assertEquals(0.64f, albumStops[3].first, 0.0001f)
        assertEquals(0.62f, albumStops[3].second.alpha, 0.001f)
    }

    @Test
    fun artistHeroPortraitSinksTitleAndControlsBelowClearZoneInLightAndDarkModes() {
        var isLight by mutableStateOf(true)
        var actualHeroHeight = 0f
        val portrait = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888)
            .apply { eraseColor(0xffb8bdd0.toInt()) }
            .asImageBitmap()
        rule.setContent {
            val tone = baseTone(analyzeCoverMood(portrait, isLight), isLight)
            val hero = ArtistHero("陶喆", portrait, tone, waiting = false, plan = null, toggle = null)
            CompositionLocalProvider(
                LocalPane provides WindowPane(412.dp, 820.dp, WindowInsets(0)),
                LocalMotion provides false,
            ) {
                Box(Modifier.size(412.dp, 820.dp)) {
                    Box(Modifier.onSizeChanged { actualHeroHeight = it.height.toFloat() }) {
                        ArtistDetailHeroCard(hero, true, false, false, {}, {}, {}, {})
                    }
                }
            }
        }
        fun verifyPortraitPlacement() {
            assertTrue("hero height must be measured", actualHeroHeight > 300f)
            val titleBounds = rule.onNodeWithText("陶喆").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            val playBounds = rule.onNodeWithContentDescription("播放热门单曲").assertIsDisplayed().fetchSemanticsNode().boundsInRoot
            assertTrue(
                "title top (${titleBounds.top}) must sit below clear portrait zone (${actualHeroHeight * ARTIST_HERO_CLEAR_RATIO})",
                titleBounds.top >= actualHeroHeight * ARTIST_HERO_CLEAR_RATIO,
            )
            assertTrue("play button must sit below title", playBounds.top >= titleBounds.bottom)
            assertEquals(
                "play button bottom must sit sunken at ARTIST_HERO_BOTTOM_PADDING_DP from hero bottom",
                ARTIST_HERO_BOTTOM_PADDING_DP.toFloat(),
                actualHeroHeight - playBounds.bottom,
                1.5f,
            )
        }
        verifyPortraitPlacement()
        rule.runOnIdle { isLight = false }
        rule.waitForIdle()
        verifyPortraitPlacement()
    }

    @Test
    fun artistHeroLandscapeSplitRendersCleanlyInLightAndDarkModes() {
        var isLight by mutableStateOf(true)
        val portrait = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888)
            .apply { eraseColor(0xffb8bdd0.toInt()) }
            .asImageBitmap()
        rule.setContent {
            val tone = baseTone(analyzeCoverMood(portrait, isLight), isLight)
            val hero = ArtistHero("陶喆", portrait, tone, waiting = false, plan = null, toggle = null)
            CompositionLocalProvider(
                LocalPane provides WindowPane(840.dp, 412.dp, WindowInsets(0)),
                LocalSplitHero provides true,
                LocalMotion provides false,
            ) {
                Box(Modifier.size(370.dp, 412.dp)) {
                    ArtistDetailHeroCard(hero, true, false, false, {}, {}, {}, {})
                }
            }
        }
        rule.onNodeWithText("陶喆").assertIsDisplayed()
        rule.onNodeWithContentDescription("播放热门单曲").assertIsDisplayed()
        rule.runOnIdle { isLight = false }
        rule.waitForIdle()
        rule.onNodeWithText("陶喆").assertIsDisplayed()
        rule.onNodeWithContentDescription("播放热门单曲").assertIsDisplayed()
    }
}
