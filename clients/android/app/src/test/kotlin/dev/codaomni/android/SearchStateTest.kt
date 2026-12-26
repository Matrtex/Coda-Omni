// 验证搜索首屏、同查询刷新、局部成功、异常和取消时的数据与指示器状态。
package dev.codaomni.android

import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SearchStateTest {
    private val result = SearchBundleResult(listOf(SongModel("1", title = "song")))

    @Test
    fun partialResultSurvivesFailureAndRefreshUntilCancelled() = runBlocking {
        val state = SearchSession(Dispatchers.Unconfined)
        val release = CompletableDeferred<Unit>()
        var resets = 0
        state.load("song", "a", this, false, { resets++ }) { partial ->
            partial(result)
            release.await()
            error("failed")
        }
        assertTrue(state.streaming && !state.result.hasContent)
        yield()
        assertTrue(state.streaming && state.result.hasContent)
        release.complete(Unit)
        yield()
        assertTrue(state.failed && !state.streaming)
        state.load("song", "a", this, false, { resets++ }) { awaitCancellation() }
        yield()
        assertEquals(1, resets)
        assertEquals(result, state.result)
        assertTrue(state.streaming)
        state.cancel()
        assertFalse(state.streaming)
        assertFalse(state.failed)
        assertEquals(result, state.result)
    }

    @Test
    fun oldFinallyCannotStopNewRequestAndEmptyIsTerminal() = runBlocking {
        val state = SearchSession(Dispatchers.Unconfined)
        state.load("song", "a", this, false, {}) { awaitCancellation() }
        yield()
        val release = CompletableDeferred<Unit>()
        state.load("other", "b", this, true, {}) {
            release.await()
            SearchBundleResult()
        }
        yield()
        assertTrue(state.streaming)
        release.complete(Unit)
        yield()
        assertFalse(state.streaming || state.failed || state.result.hasContent)
    }
}
