// 验证左上角抽屉入口打开平台管理、本地音乐与设置时保留原标签，返回后准确回到来源页。
package dev.codaomni.android

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Rule
import org.junit.Test

class NavigationDrawerTest {
    @get:Rule val rule = createAndroidComposeRule<MainActivity>()

    private fun dockTab(label: String) = rule.onNode(
        hasText(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab),
    )

    @Test
    fun settingsReturnToCurrentTab() {
        dockTab("新发现").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").performClick()
        rule.onNodeWithText("设置与关于").assertIsDisplayed().performClick()
        rule.onNodeWithText("已播放音乐缓存").assertIsDisplayed()
        rule.onNodeWithContentDescription("返回抽屉菜单").performClick()
        rule.onNodeWithContentDescription("关闭菜单").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").assertIsDisplayed()
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
    }

    @Test
    fun platformManagerAndLocalMusicReturnToSourceTab() {
        dockTab("主页").assertIsSelected()
        rule.onNodeWithContentDescription("打开导航菜单").performClick()
        rule.onNodeWithText("音乐平台与账号").assertIsDisplayed().performClick()
        dockTab("主页").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        dockTab("主页").assertIsSelected()
        rule.onNodeWithContentDescription("打开导航菜单").assertIsDisplayed()

        dockTab("新发现").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").performClick()
        rule.onNodeWithText("本地音乐").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        rule.onNodeWithContentDescription("打开导航菜单").assertIsDisplayed()
    }
}
