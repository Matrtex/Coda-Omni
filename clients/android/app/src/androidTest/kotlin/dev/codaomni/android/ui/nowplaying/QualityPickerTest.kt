// 验证只读音质无交互入口，动态音质可滚动并保留不可选原因和原始标识。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import dev.codaomni.shared.QualityTierOption
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class QualityPickerTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun undeclaredQualityIsReadOnly() {
        rule.setContent {
            QualityPillTrigger("本地原声", expanded = false, onClick = null)
            QualityPickerDropdown(true, "", onSelectQuality = { error("空目录不可切换") })
        }
        rule.onNodeWithText("本地原声").assertIsDisplayed().assertHasNoClickAction()
        rule.onNodeWithContentDescription("切换播放音质").assertDoesNotExist()
        rule.onNodeWithText("选择播放音质").assertDoesNotExist()
    }

    @Test
    fun lockedReasonsRemainVisibleAndCustomIdsArePreserved() {
        var requested = ""
        val options = (1..15).map {
            QualityTierOption("locked-$it", "档位 $it", "", available = false, reason = "受限 $it")
        } + QualityTierOption("HQ-Plus", "录音室", "")
        rule.setContent {
            QualityPickerDropdown(true, "", options, onSelectQuality = { requested = it })
        }
        rule.onNodeWithText("受限 1").assertIsDisplayed().assertIsNotEnabled()
        rule.onNodeWithText("录音室").performScrollTo().assertIsDisplayed().performClick()
        rule.runOnIdle { assertEquals("HQ-Plus", requested) }
    }
}
