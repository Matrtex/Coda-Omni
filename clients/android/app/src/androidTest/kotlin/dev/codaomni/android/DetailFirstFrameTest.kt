// 设备上验证延迟、缓存与超时三种首帧只提交一次，迟到的封面不能替换标题。
package dev.codaomni.android

import androidx.compose.runtime.*
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.screens.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class DetailFirstFrameTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun onlyOneDecisionForDelayedCachedAndTimedOutCovers() {
        val tone = baseTone(analyzeCoverMood(null, false), false)
        val renderer = WordmarkRenderer(ArtisticWordmarkFonts(InstrumentationRegistry.getInstrumentation().targetContext.assets))
        val poster = renderer.render(
            ArtisticWordmarkId.NIRVANA_TALL_SERIF, "MIRA", posterColors(InkMode.TINT, tone.canvasTop, 200f),
            WordmarkSlot(320, 120, 1f, 1f), 5,
        ) as TitleDecision.Poster
        val candidate = LockedTitle("Mira", tone, poster)
        var entry by mutableStateOf(ArtistTitleEntry(0))
        rule.setContent {
            val active = entry.locked
            val plan = (active?.decision as? TitleDecision.Poster)?.plan
            ArtistHeroTitleText(active?.title ?: "加载", tone.withPoster(plan), true, false, active == null, plan)
        }
        rule.onNodeWithContentDescription("加载").assertExists()
        rule.runOnIdle { entry.commit(449, candidate) }
        rule.onNodeWithContentDescription("Mira").assertIsDisplayed()
        rule.runOnIdle {
            entry.commit(451, candidate.copy(title = "Late"))
            assertSame(candidate, entry.locked)
            entry = ArtistTitleEntry(0).apply { commit(0, candidate) }
        }
        rule.onNodeWithContentDescription("Mira").assertIsDisplayed()
        rule.runOnIdle {
            entry = ArtistTitleEntry(0).apply {
                commit(450, candidate)
                commit(451, candidate.copy(title = "Late"))
            }
            assertEquals(TitleDecision.Plain(Reject.TIMEOUT), entry.locked?.decision)
        }
        rule.onNodeWithText("Mira").assertIsDisplayed()
    }
}
