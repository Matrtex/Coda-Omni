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
        val state = SearchState(Dispatchers.Unconfined)
        val release = CompletableDeferred<Unit>()
        var resets = 0
        state.load("song", "a", emptyList(), this, false, { resets++ }) { partial ->
            partial(result)
            release.await()
            error("failed")
        }
        assertTrue(state.busy && !state.results.hasContent)
        yield()
        assertTrue(state.busy && state.results.hasContent)
        release.complete(Unit)
        yield()
        assertTrue(state.failed && !state.busy)
        state.load("song", "a", emptyList(), this, false, { resets++ }) { awaitCancellation() }
        yield()
        assertEquals(1, resets)
        assertEquals(result, state.results)
        assertTrue(state.busy)
        state.cancel()
        assertFalse(state.busy)
        assertFalse(state.failed)
        assertEquals(result, state.results)
    }

    @Test
    fun oldFinallyCannotStopNewRequestAndEmptyIsTerminal() = runBlocking {
        val state = SearchState(Dispatchers.Unconfined)
        state.load("song", "a", emptyList(), this, false, {}) { awaitCancellation() }
        yield()
        val release = CompletableDeferred<Unit>()
        state.load("other", "b", emptyList(), this, true, {}) {
            release.await()
            SearchBundleResult()
        }
        yield()
        assertTrue(state.busy)
        release.complete(Unit)
        yield()
        assertFalse(state.busy || state.failed || state.results.hasContent)
    }
}
