// 回归首页分批可见、失败保留、空包清除和切源切号时的请求隔离。
package dev.codaomni.android

import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.RecommendationShelf
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeRecommendationsTest {
    private val state = HomeRecommendations()
    private val sources = listOf("a", "b")
    private fun shelf(id: String, title: String) =
        RecommendationShelf(id, RecommendBundleModel(listOf(SongModel(title, id, title))))

    @Test
    fun firstShelfIsUsableWhileAnotherLoadsAndOnlySuccessCanClear() = runBlocking {
        state.seed(requireNotNull(shelf("a", "cached").bundle))
        state.load("aggregate", sources, true, {}) {
            flow {
                emit(shelf("b", "fast"))
                assertFalse(state.loading)
                assertTrue(state.refreshing)
                assertEquals(listOf("cached", "fast"), state.bundle.tracks.map { it.title })
                emit(RecommendationShelf("a", null))
            }
        }
        assertTrue(state.failed)
        state.load("a", sources, true, {}) { flow { throw java.net.SocketTimeoutException() } }
        assertTrue(state.failed)
        assertEquals("cached", state.bundle.tracks.single().title)
        state.load("a", sources, false, {}) { flowOf(RecommendationShelf("a", RecommendBundleModel())) }
        assertFalse(state.failed)
        assertTrue(state.bundle.tracks.isEmpty())
        state.load("aggregate", sources, false, {}) { error("已缓存") }
        assertEquals("fast", state.bundle.tracks.single().title)
    }

    @Test
    fun lateFirstACannotOverwriteSecondAOrItsSavedSnapshot() = runBlocking {
        val release = CompletableDeferred<Unit>()
        val started = CompletableDeferred<Unit>()
        val first = launch {
            state.load("a", sources, true, { error("旧请求写盘") }) {
                flow {
                    started.complete(Unit)
                    release.await()
                    emit(shelf("a", "stale"))
                }
            }
        }
        started.await()
        state.load("b", sources, true, {}) { flowOf(shelf("b", "other")) }
        state.load("a", sources, true, {}) {
            assertTrue(state.bundle.tracks.isEmpty())
            flowOf(shelf("a", "new"))
        }
        release.complete(Unit)
        first.join()
        assertEquals("new", state.bundle.tracks.single().title)
        assertFalse(state.loading)
        state.clear()
        assertTrue(state.bundle.tracks.isEmpty())
    }

    @Test
    fun nicknameAloneNeverAuthorizesADiskSnapshot() {
        val account = PlatformAccountModel(
            sourceId = "a", name = "a", shortName = "a", loggedIn = true, supported = true,
            supportsQr = false, supportsSms = false, supportsCookie = false, hasLibrary = true, nickname = "same",
        )
        assertNull(snapshotScope("bridge", listOf(account)))
        val a = listOf(account.copy(accountId = "one"))
        val b = listOf(account.copy(accountId = "two"))
        assertNotEquals(snapshotScope("bridge", a), snapshotScope("bridge", b))
        assertNotEquals(snapshotScope("bridge", a), snapshotScope("other", a))
        val other = account.copy(sourceId = "b", accountId = "two")
        assertTrue(sameHomeAccounts(a + other, listOf(other) + a))
        assertFalse(sameHomeAccounts(a, b))
    }
}
