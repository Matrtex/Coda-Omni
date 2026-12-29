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
import androidx.compose.ui.graphics.asImageBitmap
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
}
