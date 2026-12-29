// 设备上验证封面首帧、超时与高清替换不会引起二次模板变更。
package dev.codaomni.android

import android.graphics.Bitmap
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import dev.codaomni.android.ui.screens.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class DetailFirstFrameTest {
    @get:Rule val rule = createComposeRule()

    private fun cover(color: Int) = Bitmap.createBitmap(32, 32, Bitmap.Config.ARGB_8888)
        .apply { eraseColor(color) }.asImageBitmap()

    @Test
    fun onlyOneDecisionForDelayedCachedAndTimedOutCovers() {
        var identity by mutableStateOf("delayed")
        var art by mutableStateOf<ImageBitmap?>(null)
        var description by mutableStateOf("Alternative metal")
        val committed = mutableListOf<ArtistTonePalette>()
        rule.mainClock.autoAdvance = false
        rule.setContent {
            key(identity) {
                val tone = rememberDetailTonePalette(
                    art, identity, "Korn", DetailEntityKind.ARTIST, false, "fixture", false,
                    ArtisticPageMetadata(description = description),
                )
                if (tone == null) Text("加载") else {
                    SideEffect { committed.add(tone) }
                    ArtistHeroTitleText("Korn", tone, tone.wordmarkPlan != null)
                }
            }
        }
        fun advance(ms: Long = 48) {
            rule.mainClock.advanceTimeBy(ms)
            rule.waitForIdle()
        }
        advance(120)
        rule.onNodeWithText("加载").assertIsDisplayed()
        assertTrue(committed.isEmpty())
        rule.runOnIdle { art = cover(0xFF161718.toInt()) }
        advance()
        val first = committed.first()
        assertNotNull(first.wordmarkPlan)
        assertTrue(first.fadeIn)
        rule.runOnIdle {
            art = cover(0xFF61D5FA.toInt())
            description = "8-bit pixel arcade"
        }
        advance(540)
        assertTrue(committed.all { it == first })
        rule.runOnIdle { identity = "cached" }
        advance()
        assertFalse(committed.last().fadeIn)
        assertNotNull(committed.last().wordmarkPlan)
        rule.runOnIdle {
            identity = "timeout"
            art = null
        }
        advance(540)
        val fallback = committed.last()
        assertNull(fallback.wordmarkPlan)
        rule.runOnIdle { art = cover(0xFFF3EABA.toInt()) }
        advance()
        assertEquals(fallback, committed.last())
        rule.onNodeWithText("Korn").assertIsDisplayed()
    }
}
