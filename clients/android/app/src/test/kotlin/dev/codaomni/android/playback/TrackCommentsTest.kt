// 以可控请求验证计数缓存、分页去重、同页重试和面板生命周期。
package dev.codaomni.android.playback

import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.CommentPage
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TrackCommentsTest {
    private class Fixture(scope: CoroutineScope) {
        val requests = TrackRequests(scope) {}
        val events = mutableListOf<String>()
        var account = "one"
        var fail = false
        var writable = false
        var posts = 0
        var timer = 0L
        var suspendBody = false
        var cancellations = 0
        val feed = TrackComments(scope, requests, { account }, { song, sort, offset, count, _, pinned ->
            events += if (count) "count-${song.id}" else "$sort-$offset"
            if (fail) error("断网")
            if (!count && suspendBody) {
                try {
                    awaitCancellation()
                } finally {
                    cancellations++
                }
            }
            val end = minOf(61, offset + 25)
            val items = if (count) emptyList() else (offset until end).map {
                val id = if (it == 25) 24 else it
                CommentItemModel("$id", "用户", "$sort-$id")
            }
            CommentPage(items, 61, items.size, end < 61, true, if (writable) "demo" else pinned ?: "matched",
                canPostComment = writable)
        }, publish = { _, content, _ ->
            posts++
            if (fail) throw dev.codaomni.shared.CommentPostException("请先登录该平台账号后再发表评论")
            CommentItemModel("new", "听友", content)
        }, now = { timer })

        fun start(id: String, gate: CompletableDeferred<Boolean>? = null) {
            feed.reset(SongModel(id, "demo", "标题"))
            requests.start(false, { gate?.await() ?: true }, {}, {}, {}, feed::load, feed::submitted)
        }

        suspend fun until(test: () -> Boolean) {
            withTimeout(2000) { while (!test()) yield() }
        }
    }

    @Test
    fun prefetchWaitsForAudioAndReusesOnlySuccessfulScopedCounts() = runBlocking {
        val f = Fixture(this)
        val gate = CompletableDeferred<Boolean>()
        f.feed.showStage(true)
        f.start("a", gate)
        yield()
        assertTrue(f.events.isEmpty())
        assertNull(f.feed.state.total)
        gate.complete(true)
        f.until { f.feed.state.total == 61L }
        f.feed.showStage(false)
        f.feed.showStage(true)
        f.start("b")
        f.until { "count-b" in f.events }
        f.start("a")
        f.until { f.feed.state.total == 61L }
        assertEquals(listOf("count-a", "count-b"), f.events)
        f.account = "two"
        f.fail = true
        f.feed.showStage(true)
        f.until { f.events.size == 3 }
        assertNull(f.feed.state.total)
        f.fail = false
        f.feed.showStage(true)
        f.until { f.feed.state.total == 61L }
        f.timer += 61000
        f.feed.showStage(true)
        f.until { f.events.size == 5 }
        assertTrue(f.events.all { it.startsWith("count") })
    }

    @Test
    fun paginatesBothSortsByRawCountAndDisablesCrossSourcePosts() = runBlocking {
        val f = Fixture(this)
        f.feed.showStage(true)
        f.start("a")
        f.until { f.feed.state.total == 61L }
        f.feed.showPanel(true)
        for (sort in listOf("hot", "latest")) {
            f.feed.sort(sort)
            f.until { f.feed.state.offset == 25 }
            f.fail = true
            f.feed.next()
            f.until { f.feed.state.failed }
            assertEquals(25, f.feed.state.offset)
            assertEquals(25, f.feed.state.items.size)
            f.fail = false
            f.feed.next()
            f.until { f.feed.state.offset == 50 }
            assertEquals(49, f.feed.state.items.size)
            f.feed.next()
            f.until { f.feed.state.offset == 61 }
            assertFalse(f.feed.state.more)
            assertEquals("$sort-60", f.feed.state.items.last().content)
            assertEquals(60, f.feed.state.items.size)
            assertEquals(61L, f.feed.state.total)
            assertEquals("matched", f.feed.state.source)
            f.feed.post("跨源")
            assertEquals(0, f.posts)
            assertEquals(listOf("$sort-0", "$sort-25", "$sort-25", "$sort-50"), f.events.filter { it.startsWith(sort) })
        }
    }

    @Test
    fun postRequiresReceiptAndIgnoresDuplicateSubmission() = runBlocking {
        val f = Fixture(this)
        f.writable = true
        f.feed.showStage(true)
        f.start("a")
        f.feed.showPanel(true)
        f.until { f.feed.state.canPostComment }
        f.fail = true
        f.feed.post("失败")
        f.until { !f.feed.state.posting }
        assertEquals("请先登录该平台账号后再发表评论", f.feed.state.postError)
        assertEquals(61L, f.feed.state.total)
        f.fail = false
        f.feed.post(" 成功 ")
        f.feed.post("重复")
        f.until { f.feed.state.posted == 1 }
        assertEquals(2, f.posts)
        assertEquals("成功", f.feed.state.items.first().content)
        assertEquals(62L, f.feed.state.total)
        assertNull(f.feed.state.postError)
    }

    @Test
    fun closeSortAndTrackChangeCancelOldRequests() = runBlocking {
        val f = Fixture(this)
        f.feed.showStage(true)
        f.start("a")
        f.until { f.feed.state.total == 61L }
        f.suspendBody = true
        f.feed.showPanel(true)
        f.until { "hot-0" in f.events }
        f.feed.sort("latest")
        f.until { "latest-0" in f.events }
        f.feed.showPanel(false)
        f.until { f.cancellations == 2 }
        f.feed.showPanel(true)
        f.until { f.events.count { it == "latest-0" } == 2 }
        f.suspendBody = false
        f.start("b")
        f.until { f.feed.state.offset == 25 }
        assertEquals(3, f.cancellations)
        assertEquals("hot", f.feed.state.sort)
        assertEquals("hot-0", f.feed.state.items.first().content)
    }

    @Test
    fun reopeningAfterAccountChangeLoadsANewBody() = runBlocking {
        val f = Fixture(this)
        f.feed.showStage(true)
        f.start("song")
        f.until { f.feed.state.total != null }
        f.feed.showPanel(true)
        f.until { f.feed.state.items.isNotEmpty() }
        f.feed.showStage(false)
        f.account = "two"
        f.feed.showStage(true)
        f.until { f.feed.state.total != null }
        assertTrue(f.feed.state.items.isEmpty())
        f.feed.showPanel(true)
        f.until { f.feed.state.items.isNotEmpty() }
        assertEquals(2, f.events.count { it == "hot-0" })
    }
}
