// 在窄屏搜索栏验证唱片墙刷新、输入、清空和搜索操作不会相互触发。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.SearchSession
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.nowplaying.LandscapePlaylistCoverFlow
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test

class AlbumSearchBarTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun refreshSharesTheInputRowAndYieldsToSearchWhileTyping() {
        val query = mutableStateOf("")
        val albumsAvailable = mutableStateOf(true)
        var refreshes = 0
        val searches = mutableListOf<String>()
        rule.setContent {
            Box(Modifier.width(280.dp)) {
                AlbumSearchBar(
                    keyword = query.value,
                    hasResults = false,
                    showRefresh = albumsAvailable.value && query.value.isBlank(),
                    spec = LiquidGlassSpec.Dark.overAlbumWall(),
                    onKeywordChange = { query.value = it },
                    onClearSearch = { query.value = "" },
                    onSearch = { searches.add(query.value) },
                    onRefresh = { refreshes++ },
                )
            }
        }
        val input = rule.onNode(hasSetTextAction())
        val refresh = rule.onNodeWithContentDescription("唱片墙换一批")
        val search = rule.onNodeWithText("搜索")
        search.assertDoesNotExist()
        val row = input.getUnclippedBoundsInRoot()
        val action = refresh.assertIsDisplayed().getUnclippedBoundsInRoot()
        assertEquals((row.top + row.bottom).value / 2f, (action.top + action.bottom).value / 2f, 1f)
        refresh.performClick()
        input.performClick().performTextInput("演示")
        refresh.assertDoesNotExist()
        input.performImeAction()
        search.assertIsDisplayed().performClick()
        rule.onNodeWithContentDescription("清空并返回唱片墙").performClick()
        refresh.assertIsDisplayed()
        rule.runOnIdle {
            assertEquals(1, refreshes)
            assertEquals(listOf("演示", "演示"), searches)
            albumsAvailable.value = false
        }
        refresh.assertDoesNotExist()
    }

    @Test
    fun focusShowsCachedHotTermsAndTypingSuggestsLocallyUntilSubmit() {
        val query = mutableStateOf("")
        val submitted = mutableListOf<String>()
        rule.setContent {
            val context = LocalContext.current
            val feed = remember {
                val storage = AndroidLocalStore(context)
                storage.putString("hot:aggregate", "热门样本")
                AppFeedState(storage)
            }
            SearchScreen(
                bridge = remember { BridgeApiClient() }, feedState = feed,
                localTracks = listOf(SongModel("test", title = "夜航样本")),
                keyword = query.value, onKeywordChange = { query.value = it },
                selectedSourceId = "aggregate", onSelectSourceId = {},
                session = remember { SearchSession() }, activeSongKey = null, activePlaylistKey = null,
                isPlaying = false, isLight = false, onSearch = { submitted.add(query.value) },
                onClearSearch = { query.value = "" }, onPlayList = { _, _, _ -> },
                onTogglePlayPause = {}, onEnqueueNext = {}, onAddToQueue = {}, onShowToast = {},
            )
        }
        val input = rule.onNode(hasSetTextAction())
        val hot = rule.onNodeWithText("热门样本")
        hot.assertDoesNotExist()
        input.performClick()
        hot.assertIsDisplayed()
        input.performTextInput("夜")
        hot.assertDoesNotExist()
        rule.waitUntil(3000) { rule.onAllNodesWithText("夜航样本").fetchSemanticsNodes().isNotEmpty() }
        rule.runOnIdle { assertEquals(emptyList<String>(), submitted) }
        rule.onNodeWithText("夜航样本").performClick()
        rule.runOnIdle { assertEquals(listOf("夜航样本"), submitted) }
        rule.onNodeWithContentDescription("清空并返回唱片墙").performClick()
        hot.assertDoesNotExist()
    }

    @Test
    fun lateHigherRankedRowsAndStreamCompletionKeepTheVisibleSongAtItsOffset() {
        val session = SearchSession()
        val ticket = session.begin("样本", "aggregate", emptyList())
        val fast = List(40) { SongModel("$it", "fast", "样本$it") }
        session.publish(ticket, SearchBundleResult(fast))
        rule.setContent {
            val context = LocalContext.current
            SearchScreen(
                bridge = remember { BridgeApiClient() },
                feedState = remember { AppFeedState(AndroidLocalStore(context)) },
                keyword = "样本", onKeywordChange = {}, selectedSourceId = "aggregate",
                onSelectSourceId = {}, session = session, activeSongKey = null, activePlaylistKey = null,
                isPlaying = false, isLight = false, onSearch = {}, onClearSearch = {},
                onPlayList = { _, _, _ -> }, onTogglePlayPause = {}, onEnqueueNext = {},
                onAddToQueue = {}, onShowToast = {},
            )
        }
        rule.onNode(hasScrollToIndexAction() and hasAnyDescendant(hasText("单曲"))).performScrollToIndex(12)
        rule.onNode(hasScrollToIndexAction() and hasAnyDescendant(hasText("样本12")))
            .performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, 39f) }
        val anchor = rule.onNodeWithText("样本12", useUnmergedTree = true)
        val top = anchor.getUnclippedBoundsInRoot().top.value
        rule.runOnIdle {
            val late = List(12) { SongModel("$it", "slow", "精确样本$it") }
            session.publish(ticket, SearchBundleResult(late + fast))
            session.finish(ticket)
        }
        assertEquals(top, anchor.getUnclippedBoundsInRoot().top.value, 0.5f)
    }

    @Test
    fun rapidSwipesArtworkAndReopeningKeepSelectedCover() {
        val queue = List(13) { SongModel("$it", "demo", "歌曲$it") }
        val active = mutableStateOf(0)
        val open = mutableStateOf(true)
        val art = mutableStateOf<ImageBitmap?>(null)
        rule.setContent {
            if (open.value) {
                Box(Modifier.width(400.dp).height(260.dp).testTag("flow")) {
                    LandscapePlaylistCoverFlow(queue, active.value, art.value, false, {}) { active.value = it }
                }
            }
        }
        val flow = rule.onNodeWithTag("flow")
        rule.mainClock.autoAdvance = false
        repeat(2) {
            flow.performTouchInput { swipeLeft(durationMillis = 100L) }
            rule.mainClock.advanceTimeByFrame()
        }
        rule.mainClock.autoAdvance = true
        rule.runOnIdle {
            assertTrue(active.value != 0)
            art.value = ImageBitmap(16, 16)
        }
        val title = rule.onNodeWithText(queue[active.value].title, useUnmergedTree = true)
        title.assertIsDisplayed()
        rule.runOnIdle { open.value = false }
        rule.runOnIdle { open.value = true }
        title.assertIsDisplayed()
    }
}
