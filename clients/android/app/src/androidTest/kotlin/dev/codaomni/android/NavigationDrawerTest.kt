// 验证账户菜单打开平台管理、本地音乐与设置时保留原标签，返回后准确回到来源页。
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
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("设置与关于").assertIsDisplayed().performClick()
        rule.onNodeWithText("音频缓存").assertIsDisplayed()
        rule.onNodeWithText("外观与播放").assertIsDisplayed()
        rule.onNodeWithContentDescription("返回").performClick()
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
    }

    @Test
    fun platformManagerAndReportReturnToSourceTab() {
        dockTab("主页").assertIsSelected()
        rule.onNodeWithContentDescription("打开目录").assertDoesNotExist()
        dockTab("新发现").performClick()
        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("音乐平台与插件").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()

        rule.onNodeWithContentDescription("打开目录").performClick()
        rule.onNodeWithText("听歌报告").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        dockTab("我的").assertIsNotSelected()
        rule.onNodeWithContentDescription("返回").assertIsDisplayed().performClick()
        dockTab("新发现").assertIsSelected()
        rule.onNodeWithContentDescription("打开目录").assertIsDisplayed()
    }
}
