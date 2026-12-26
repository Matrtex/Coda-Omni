// 回归搜索切词、清空、资料库范围与本地联想。
package dev.codaomni.android

import dev.codaomni.android.ui.nowplaying.nearestCoverSlot
import dev.codaomni.android.ui.nowplaying.selectedCoverIndex
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchSessionTest {
    private val song = SongModel("one", "demo", "夜航", "夜雨", "夜晚")
    private val list = PlaylistItemModel("list", name = "夜曲")

    @Test
    fun latePartialAndFinallyCannotReplaceNewLoadingOrResults() {
        val session = SearchSession()
        val stale = session.begin("旧", "a", emptyList())
        val current = session.begin("夜", "b", emptyList())
        session.publish(stale, SearchBundleResult(listOf(song)))
        session.finish(stale)
        assertTrue(session.searching)
        assertTrue(session.result.songs.isEmpty())
        session.publish(current, SearchBundleResult(listOf(song)))
        assertFalse(session.searching)
        assertTrue(session.streaming)
        session.reset()
        session.publish(current, SearchBundleResult(listOf(song)))
        assertFalse(session.submitted)
        assertFalse(session.streaming)
        assertTrue(session.result.songs.isEmpty())
        session.begin("夜", "library", listOf(list, list, list.copy(name = "其他")))
        assertFalse(session.streaming)
        assertEquals(listOf(list), session.playlists)
    }

    @Test
    fun suggestionsIncludeEachLocalSourceAndDeduplicateBeforeLimit() {
        assertEquals(60L, SUGGEST_DELAY_MS)
        val result = localSuggestions("夜", listOf(" 夜色 ", "夜色", "夜"), listOf("夜色", "夜景"),
            listOf(song), listOf(list), listOf("夜A", "夜a", "夜B", "夜C"))
        assertEquals(listOf("夜色", "夜景", "夜航", "夜雨", "夜晚", "夜曲", "夜A", "夜B"), result)
        assertTrue(localSuggestions(" ", listOf("夜"), emptyList(), emptyList(), emptyList(), emptyList()).isEmpty())
    }

    @Test
    fun coverSelectionFollowsQueueKeyAndShortestPathOnWrap() {
        val other = song.copy(id = "two")
        assertEquals(1, selectedCoverIndex(listOf(other, song.copy(coverUrl = "late")), 0, song.songKey))
        assertEquals(2, selectedCoverIndex(listOf(song, other, song), 2, song.songKey))
        assertEquals(-1, nearestCoverSlot(0, 6, 7))
        assertEquals(7, nearestCoverSlot(6, 0, 7))
        assertEquals(1, nearestCoverSlot(-12, 1, 2))
        for (slot in -200..200) {
            val next = nearestCoverSlot(slot, 2, 7)
            assertEquals(2, Math.floorMod(next, 7))
            assertTrue(kotlin.math.abs(slot - next) <= 3)
        }
    }
}
