// 验证左上角进入设置、抽屉内返回与关闭后保留原页面。
package dev.codaomni.android

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Rule
import org.junit.Test

class NavigationDrawerTest {
    @get:Rule val rule = createAndroidComposeRule<MainActivity>()

    @Test
    fun settingsReturnToCurrentTab() {
        rule.onNodeWithText("新发现").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").performClick()
        rule.onNodeWithText("设置与关于").assertIsDisplayed().performClick()
        rule.onNodeWithText("已播放音乐缓存").assertIsDisplayed()
        rule.onNodeWithContentDescription("返回抽屉菜单").performClick()
        rule.onNodeWithContentDescription("关闭菜单").performClick()
        rule.onNodeWithContentDescription("打开导航菜单").assertIsDisplayed()
    }
}
