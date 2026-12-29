// 回归验证搜索框输入关键词、展示结果后点击右侧清空按钮能立即清空关键词与结果并返回探索墙。

package dev.codaomni.android.ui.screens

import android.content.ComponentName
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.printToString
import androidx.test.ext.junit.rules.ActivityScenarioRule
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.SearchSession
import dev.codaomni.android.WindowContent
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.LocalGlassSpec
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private fun searchClearTestRule(): AndroidComposeTestRule<ActivityScenarioRule<ComponentActivity>, ComponentActivity> {
    val app = RuntimeEnvironment.getApplication()
    shadowOf(app.packageManager).addActivityIfNotPresent(ComponentName(app, ComponentActivity::class.java))
    return createAndroidComposeRule<ComponentActivity>()
}

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-mdpi")
class SearchClearRegressionTest {
    @get:Rule val rule = searchClearTestRule()

    @Test
    fun clickingClearButtonImmediatelyClearsKeywordAndResults() {
        val keyword = mutableStateOf("")
        val session = SearchSession()
        rule.setContent {
            val spec = LiquidGlassSpec.Light
            val feed = remember { AppFeedState(AndroidLocalStore(rule.activity)) }
            CompositionLocalProvider(LocalGlassSpec provides spec, LocalMotion provides false) {
                Box(Modifier.fillMaxSize()) {
                    SearchScreen(
                        bridge = remember { BridgeApiClient() },
                        feedState = feed,
                        keyword = keyword.value,
                        onKeywordChange = {
                            if (it != keyword.value) session.reset()
                            keyword.value = it
                        },
                        selectedSourceId = "aggregate",
                        onSelectSourceId = {},
                        session = session,
                        activeSongKey = null,
                        activePlaylistKey = null,
                        isPlaying = false,
                        isLight = true,
                        onSearch = {
                            val ticket = session.begin(keyword.value, "aggregate", emptyList())
                            session.publish(
                                ticket,
                                SearchBundleResult(
                                    songs = listOf(SongModel("s1", "netease", "紧急联络人", artistText = "汤令山")),
                                ),
                            )
                            session.finish(ticket)
                        },
                        onShowToast = {},
                        onClearSearch = {
                            session.reset()
                            keyword.value = ""
                        },
                        onPlayList = { _, _, _ -> },
                        onEnqueueNext = {},
                    )
                }
            }
        }

        // 输入关键词 -> 触发搜索 -> 结果可见
        val input = rule.onNode(hasSetTextAction())
        input.performClick()
        input.performTextInput("汤令山")
        rule.waitForIdle()
        assertEquals("汤令山", keyword.value)
        val searchNode = rule.onNodeWithText("搜索")
        val sb = searchNode.fetchSemanticsNode().boundsInRoot
        val rootB = rule.onRoot().fetchSemanticsNode().boundsInRoot
        assertTrue("search=$sb root=$rootB", sb.width > 0f && sb.height > 0f && sb.right <= rootB.right && sb.bottom <= rootB.bottom)
        searchNode.performClick()
        rule.waitForIdle()
        rule.onNodeWithText("紧急联络人").assertIsDisplayed()

        // 点击搜索框内右侧「×」清空按钮 -> 关键词与结果立即清空并回到初始提示态
        val clearNode = rule.onNodeWithContentDescription("清空并返回唱片墙").assertIsDisplayed()
        val clearBounds = clearNode.fetchSemanticsNode().boundsInRoot
        assertTrue("清空按钮热区应 >= 40dp", clearBounds.width >= 40f && clearBounds.height >= 40f)
        clearNode.performClick()
        rule.waitForIdle()

        assertEquals("", keyword.value)
        assertTrue(session.result.songs.isEmpty())
        rule.onNodeWithText("紧急联络人").assertDoesNotExist()
        rule.onNodeWithText("搜索").assertDoesNotExist()
        rule.onNodeWithText("搜索歌曲、歌手或专辑…", useUnmergedTree = true).assertIsDisplayed()

        // 清空后再次输入不受清空防回写门控阻塞。
        rule.onNode(hasSetTextAction()).performClick()
        rule.onNode(hasSetTextAction()).performTextInput("周杰伦")
        rule.waitForIdle()
        assertEquals("周杰伦", keyword.value)
        rule.onNodeWithText("搜索").assertIsDisplayed()
    }
}
