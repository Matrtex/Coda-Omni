// 检查杂志首页的横向歌单和精选画廊两侧留白。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.ui.components.HomeLayout
import dev.codaomni.android.ui.components.HomeLayoutChoice
import dev.codaomni.android.ui.components.LocalHomeLayout
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class HomeMagazineTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun shelvesReachSafeEndButLeaveTrailingSpaceAfterLastCard() {
        rule.setContent {
            val context = LocalContext.current
            CompositionLocalProvider(LocalDensity provides Density(1f), LocalHomeLayout provides HomeLayoutChoice(HomeLayout.E)) {
                Box(Modifier.size(380.dp, 960.dp).padding(start = 12.dp, end = 24.dp)) {
                    HomeScreen(
                        feedState = remember { AppFeedState(AndroidLocalStore(context)) },
                        homeListState = rememberLazyListState(), authPlatforms = emptyList(),
                        localTracks = List(8) { SongModel("local-$it", title = "样本$it") },
                        activeSongKey = null, activePlaylistKey = null, isPlaying = false, isLight = true,
                        onRetry = {}, onPlayTracks = { _, _, _ -> },
                        onEnqueueNext = {}, onOpenPlatforms = {}, onNavigate = {}, onProfile = {},
                    )
                }
            }
        }
        val rows = rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.HorizontalScrollAxisRange))
        // 编辑画廊与我的歌单之后才是精选横排。
        val editorial = rows[2]
        val bounds = editorial.fetchSemanticsNode().boundsInRoot
        assertEquals(32f, bounds.left, 0.5f)
        assertEquals(356f, bounds.right, 0.5f)
        assertEquals(bounds.left, rule.onNodeWithText("为你精选").fetchSemanticsNode().boundsInRoot.left, 0.5f)
        editorial.performScrollToIndex(7)
        val tail = editorial.fetchSemanticsNode().children.last().boundsInRoot
        assertEquals(172f, tail.width, 0.5f)
        assertEquals(20f, bounds.right - tail.right, 0.5f)
    }

}
