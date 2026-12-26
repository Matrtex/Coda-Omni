// 验证评论响应解析、跨源候选过滤和紧凑角标边界。
package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CommentPageTest {
    @Test
    fun lightweightResultsSkipBodyAndMissingTotalsStayUnknown() {
        val response = JSONObject("""{"items":[{"id":"a","content":"一","timeStr":"今天","likedCount":2,"user":{"nickname":"甲","avatarUrl":"/api/a"}},null]}""")
        val count = parseCommentPage(response, CommentQuery("hot", 0, true), "other")
        assertNull(count.total)
        assertTrue(count.items.isEmpty())
        val page = parseCommentPage(response.put("total", 61), CommentQuery("hot", 25, false), "other", "https://test.invalid")
        assertEquals(2, page.rawCount)
        assertEquals(61L, page.total)
        assertEquals("other", page.matchedSourceId)
        assertTrue(page.hasMore)
        val row = page.items.single()
        assertEquals("今天", row.timeLabel)
        assertEquals(2, row.likedCount)
        assertEquals("https://test.invalid/api/a", row.avatarUrl)
        val query = CommentQuery("latest", 0, false)
        assertFalse(parseCommentPage(response.put("supported", false), query, "local").supported)
        assertTrue(runCatching { parseCommentPage(JSONObject(), query, "local") }.isFailure)
    }

    @Test
    fun checksOriginalArtistAndVersion() {
        val song = SongModel("a", "one", "标题", "原声歌手", durationMs = 180000)
        val hit = song.copy(id = "b", sourceId = "two")
        val rejected = listOf(hit.copy(title = "标题（翻唱）"), hit.copy(title = "标题 (伴奏)"),
            hit.copy(title = "标题 (Live)"), hit.copy(artistText = "其他人"), hit.copy(title = "标题二"))
        assertNull(matchCommentSong(song, "two", rejected))
        assertEquals(hit, matchCommentSong(song, "two", rejected + hit))
        assertEquals(listOf("999", "999+", "1万", "10万+"),
            listOf(999L, 1000L, 10000L, 100000L).map(MusicFormatters::formatCommentCountCompact))
    }
}
