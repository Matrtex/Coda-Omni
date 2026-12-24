// 在窄屏搜索栏验证唱片墙刷新、输入、清空和搜索操作不会相互触发。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.LiquidGlassSpec
import org.junit.Assert.assertEquals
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
}
