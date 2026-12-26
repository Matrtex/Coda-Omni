// 以可控的时钟与候选流模拟倒计时接管、失败保护和最新暂停位置。
package dev.codaomni.android.playback

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.*
import org.junit.Test

class PlaybackTransitionsTest {
    @Test
    fun countdownRunsOnceStopsAfterFiveAndResetsOnRecovery() = runBlocking {
        val prompts = mutableListOf<String>()
        var jumps = 0
        var elapsed = 0L
        val skip = AutoSkip(this, { true }, prompts::add, { jumps++ }) { elapsed += it }
        repeat(5) {
            skip.fail("失败")
            skip.fail("重复回调")
            yield()
            assertEquals(it + 1, jumps)
            assertEquals((it + 1) * 4_000L, elapsed)
            skip.cancel(reset = false)
        }
        skip.fail("失败")
        yield()
        assertEquals(5, jumps)
        assertTrue(prompts.last().contains("停止自动切换"))
        skip.cancel()
        skip.fail("失败")
        yield()
        assertEquals(6, jumps)
    }

    @Test
    fun userTakeoverAndQueueChangesInvalidatePendingSkip() = runBlocking {
        var eligible = true
        val gate = CompletableDeferred<Unit>()
        val skip = AutoSkip(this, { eligible }, {}, { fail("不应跳转") }) { gate.await() }
        skip.fail("网络")
        yield()
        assertTrue(skip.message!!.contains("4 秒"))
        skip.cancel()
        skip.fail("网络")
        yield()
        eligible = false
        gate.complete(Unit)
        yield()
    }

    @Test
    fun replacementFollowsSeekAndPauseWhilePreparing() = runBlocking {
        var pos = 100L
        var playing = true
        val prepared = mutableListOf<Long>()
        var committed: Boolean? = null
        assertTrue(replaceWhenReady({ true }, { pos }, { playing }, { target ->
            prepared.add(target)
            pos = 80_000
            playing = false
            true
        }) { committed = it })
        assertEquals(listOf(100L, 80_000L), prepared)
        assertEquals(false, committed)
    }

    @Test
    fun rejectedOrCancelledCandidateNeverReplacesPlayer() = runBlocking {
        var current = true
        assertFalse(replaceWhenReady({ current }, { 0 }, { true }, { false }) { fail() })
        assertFalse(replaceWhenReady({ current }, { 0 }, { true }, { current = false; true }) { fail() })
        val job = launch {
            replaceWhenReady({ true }, { 0 }, { true }, { awaitCancellation() }) { fail() }
        }
        yield()
        job.cancelAndJoin()
    }
}
