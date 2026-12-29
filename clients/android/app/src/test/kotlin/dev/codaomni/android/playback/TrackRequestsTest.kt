// 用可控的挂起点验证播放请求顺序、连续切歌取消与评论按需加载。

package dev.codaomni.android.playback

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TrackRequestsTest {
    private class Fixture(scope: CoroutineScope) {
        val events = mutableListOf<String>()
        val stabilize = CompletableDeferred<Unit>()
        val skip = CompletableDeferred<Unit>()
        val requests = TrackRequests(scope) { ms ->
            when (ms) {
                80L -> skip.await()
                150L -> stabilize.await()
                else -> error("意外的请求延时")
            }
        }

        fun start(
            id: String,
            local: Boolean = false,
            comments: suspend () -> Boolean = { true },
            lyrics: suspend () -> Unit = {},
            submit: suspend () -> Boolean = { true },
        ) = requests.start(
            local = local,
            submit = {
                events += "audio-$id"
                submit()
            },
            onResolved = { events += "resolved-$id" },
            artwork = {},
            lyrics = { events += "lyrics-$id"; lyrics() },
            loadComments = {
                events += "comments-$id"
                comments()
            },
        )

        suspend fun expect(event: String) {
            withTimeout(2_000L) {
                while (event !in events) yield()
            }
        }
    }

    @Test
    fun unreadablePluginJournalDoesNotBlockOfflinePlayback() = runBlocking {
        val dir = java.nio.file.Files.createTempDirectory("coda-unreadable").toFile()
        try {
            val marker = java.io.File(dir, ".install-intent.json").apply { writeText("{") }
            repeat(2) {
                val bridge = dev.codaomni.shared.BridgeApiClient(storage = dev.codaomni.shared.MemoryDirectStorage(dir))
                assertTrue(bridge.pluginEngine.recoveryRequired)
                assertTrue(!bridge.checkHealth() && bridge.listPlugins().isEmpty())
                val f = Fixture(this)
                f.start("local", local = true)
                f.expect("lyrics-local")
                assertTrue("audio-local" in f.events)
                f.requests.cancel()
                assertEquals("{", marker.readText())
            }
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun firstTapIsImmediateAndMetadataCannotCompeteWithAudio() = runBlocking {
        val f = Fixture(this)
        val submitted = CompletableDeferred<Boolean>()
        f.start("one") { submitted.await() }
        f.expect("audio-one")
        yield()
        assertEquals(listOf("audio-one"), f.events)
        submitted.complete(true)
        f.expect("resolved-one")
        assertEquals(2, f.events.size)
        f.stabilize.complete(Unit)
        f.expect("lyrics-one")
        assertTrue(f.events.none { it.startsWith("qualities-") })
        assertTrue(f.events.none { it.startsWith("comments-") })
    }

    @Test
    fun repeatedSkipsResolveOnlyLastChoiceAndIgnoreCancelledCompletion() = runBlocking {
        val f = Fixture(this)
        f.start("a") { runCatching { awaitCancellation() }.getOrDefault(true) }
        f.expect("audio-a")
        f.start("b")
        yield()
        f.start("a")
        yield()
        assertEquals(listOf("audio-a"), f.events)
        f.skip.complete(Unit)
        f.expect("resolved-a")
        f.start("c")
        f.stabilize.complete(Unit)
        f.expect("lyrics-c")
        assertEquals(listOf("audio-a", "audio-a", "audio-c"), f.events.filter { it.startsWith("audio-") })
        assertEquals(1, f.events.count { it == "resolved-a" })
        assertTrue(f.events.none { it == "lyrics-a" || it == "qualities-a" })
    }

    @Test
    fun commentsWaitForSubmissionAndCancelWhenClosed() = runBlocking {
        val f = Fixture(this)
        var attempts = 0
        var cancelled = false
        f.requests.showComments(true)
        f.start("song", comments = {
            if (++attempts == 1) {
                try { awaitCancellation() } finally { cancelled = true }
            }
            true
        })
        f.expect("resolved-song")
        assertEquals(0, attempts)
        f.stabilize.complete(Unit)
        f.expect("comments-song")
        f.requests.showComments(false)
        yield()
        assertTrue(cancelled)
        f.requests.showComments(true)
        yield()
        f.requests.showComments(false)
        f.requests.showComments(true)
        yield()
        assertEquals(2, attempts)
        f.requests.changeCommentSort()
        yield()
        assertEquals(3, attempts)
    }

    @Test
    fun localQueueAndFailureDoNotStartUnneededRequests() = runBlocking {
        val f = Fixture(this)
        f.start("offline") { false }
        f.expect("resolved-offline")
        f.start("local", local = true)
        f.expect("lyrics-local")
        f.start("clear")
        f.expect("resolved-clear")
        f.requests.cancel()
        f.stabilize.complete(Unit)
        yield()
        assertTrue(f.events.none { it.startsWith("qualities-") || it == "lyrics-clear" || it == "lyrics-offline" })
    }

    @Test
    fun slowLyricsAreCancelledEvenWhenReturningToTheSameTrack() = runBlocking {
        val f = Fixture(this)
        f.stabilize.complete(Unit)
        var cancelled = false
        f.start("one", lyrics = {
            try {
                awaitCancellation()
            } finally {
                cancelled = true
            }
        })
        f.expect("lyrics-one")
        f.start("two")
        f.expect("lyrics-two")
        assertTrue(cancelled)
        f.start("one", lyrics = { f.events += "current-lyrics" })
        f.expect("current-lyrics")
        assertEquals(2, f.events.count { it == "lyrics-one" })
    }
}
