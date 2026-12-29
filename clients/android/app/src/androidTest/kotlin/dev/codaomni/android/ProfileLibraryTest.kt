// 验证个人页入口、分类切换和歌单草稿取消，测试期间不改写用户曲库。
package dev.codaomni.android

import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.screens.LibraryFilters
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.groupUserPlaylistsByPlatform
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class ProfileLibraryTest {
    @get:Rule val rule = createAndroidComposeRule<MainActivity>()

    private fun openProfile() {
        rule.onNodeWithText("我的").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").assertDoesNotExist()
        rule.onNodeWithContentDescription("切换深浅主题").assertIsDisplayed()
    }

    @Test fun profileShortcutsReturnToSelectedTab() {
        openProfile()
        listOf("设置与关于", "管理音乐平台与账号").forEach {
            rule.onNodeWithContentDescription(it).performClick()
            rule.onNodeWithContentDescription("返回").performClick()
            rule.onNodeWithText("我的歌单").assertExists()
        }
        listOf("我喜欢的", "最近播放", "本地音乐").forEach {
            rule.onNodeWithText(it).performClick()
            rule.onNodeWithContentDescription("返回").performClick()
            rule.onNodeWithContentDescription("刷新歌单").assertExists()
        }
    }

    @Test fun cancellingDraftAndManagementDoesNotSubmit() {
        openProfile()
        rule.waitUntil(8_000) { rule.onAllNodesWithText("新建").fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithText("新建").performClick()
        rule.onNodeWithText("保存").assertIsNotEnabled()
        rule.onNodeWithContentDescription("歌单名称").performTextInput("仅供测试的草稿")
        rule.onNodeWithText("保存").assertIsEnabled()
        rule.onNodeWithText("取消").performClick()
        rule.onNodeWithText("新建歌单").assertDoesNotExist()
        rule.onNodeWithText("更多").performClick()
        rule.onNodeWithText("导入").assertIsDisplayed()
        rule.onNodeWithText("导出全部").assertIsDisplayed()
        rule.onNodeWithText("仅供测试的草稿").assertDoesNotExist()
        rule.onNodeWithText("完成").performClick()
        rule.onNodeWithText("导入").assertDoesNotExist()
    }
}

class ProfileFilterTest {
    @get:Rule val rule = createComposeRule()

    @Test fun selectionUsesOriginalGroupKeysInBothThemes() {
        val groups = groupUserPlaylistsByPlatform(listOf(
            PlaylistItemModel("a", name = "测试创建"),
            PlaylistItemModel("b", name = "测试收藏", isSubscribed = true),
        ))
        var selected by mutableStateOf("all")
        rule.setContent {
            CompositionLocalProvider(LocalDensity provides Density(2f)) {
                Box(Modifier.width(360.dp)) {
                    LibraryFilters(groups, selected, LiquidGlassSpec.of(selected == "all")) { selected = it }
                }
            }
        }
        listOf("收藏的歌单" to groups[1].key, "创建的歌单" to groups[0].key, "全部" to "all").forEach { (label, key) ->
            rule.onNodeWithText(label).performClick().assertIsSelected()
            rule.runOnIdle { assertEquals(key, selected) }
        }
    }
}
