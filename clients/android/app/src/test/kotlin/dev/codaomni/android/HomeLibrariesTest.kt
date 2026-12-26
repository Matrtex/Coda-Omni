// 回归多平台同步、账号隔离、本机收藏和旧版恢复。

package dev.codaomni.android

import dev.codaomni.shared.AccountLibrary
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeLibrariesTest {
    private val stored = mutableListOf<List<SongModel>>()
    private val state = AccountLibraryState(null, emptyList()) { stored.add(it) }
    private fun song(source: String, id: String = "one") = SongModel(id, source, title = id)
    private fun account(source: String) = PlatformAccountModel(
        sourceId = source, name = source, shortName = source, loggedIn = true,
        supported = true, supportsQr = false, supportsSms = false, supportsCookie = false, hasLibrary = true,
    )
    private fun data(source: String, id: String = "one") = AccountLibrary(
        listOf(PlaylistItemModel(id = id, sourceId = source, name = id)),
        listOf(song(source, id)),
    )

    @Test
    fun syncsEveryEnabledAccountOnceAndKeepsSourceOrder() = runBlocking {
        val calls = mutableListOf<String>()
        val accounts = listOf(
            account("b"), account("a"), account("b"), account("c").copy(enabled = false),
            account("d").copy(loggedIn = false), account("e").copy(hasLibrary = false),
        )
        state.sync(state.beginSync(), accounts) { source ->
            calls.add(source)
            data(source)
        }
        assertEquals(listOf("a", "b"), calls.sorted())
        assertEquals(listOf("b", "a"), state.playlists.map { it.sourceId })
        assertEquals(listOf(song("b"), song("a")), state.likes)
        assertTrue(stored.isEmpty())
        assertFalse(state.syncing)
    }

    @Test
    fun logoutClearsOnlyThatAccountAndKeepsExplicitOnlineAndOfflineFavorites() = runBlocking {
        state.toggle(song("local"))
        state.toggle(song("a"))
        state.sync(state.beginSync(), listOf(account("a"), account("b"))) { data(it) }
        assertEquals(3, state.likes.size)
        val ticket = state.beginSync("a")
        assertEquals(listOf("b"), state.playlists.map { it.sourceId })
        state.sync(ticket, listOf(account("b"))) { data(it) }
        state.sync(state.beginSync("b"), emptyList()) { error("退出后不应再读取") }
        assertEquals(listOf("a:one", "local:one"), state.likes.map { it.songKey })
        assertTrue(state.likes.all { it.likedAt != null })
        assertEquals(state.likes, stored.last())
        assertTrue(state.playlists.isEmpty())
    }

    @Test
    fun lateResponseCannotRestoreThePreviousAccountEvenWithTheSameNickname() = runBlocking {
        val gate = CompletableDeferred<Unit>()
        val started = CompletableDeferred<Unit>()
        val old = launch {
            state.sync(state.beginSync(), listOf(account("a"))) {
                started.complete(Unit)
                gate.await()
                data(it, "old")
            }
        }
        started.await()
        val ticket = state.beginSync("a")
        assertTrue(state.syncing)
        state.sync(ticket, listOf(account("a"))) { data(it, "new") }
        gate.complete(Unit)
        old.join()
        assertEquals(listOf(song("a", "new")), state.likes)
        assertEquals("new", state.playlists.single().id)
        assertFalse(state.syncing)
    }

    @Test
    fun keepsSameAccountOnFailureButHonorsEmptyAndChangedAccounts() = runBlocking {
        val accounts = listOf(account("a"), account("b"))
        state.sync(state.beginSync(), accounts) { data(it) }
        state.sync(state.beginSync(), accounts) {
            if (it == "b") error("暂不可用") else AccountLibrary(emptyList(), emptyList())
        }
        assertTrue(state.failed)
        assertEquals(listOf(song("b")), state.likes)
        state.sync(state.beginSync("b"), accounts) { null }
        assertTrue(state.likes.isEmpty())
        assertTrue(state.playlists.isEmpty())
    }

    @Test
    fun manualSyncReplacesOnlyTheChosenSourceAndNeverSavesCloudRows() = runBlocking {
        val accounts = listOf(account("a"), account("b"))
        state.sync(state.beginSync(), accounts) { data(it) }
        state.sync(state.beginSync(), accounts, "a") {
            assertEquals("a", it)
            data(it, "updated")
        }
        assertEquals(listOf(song("a", "updated"), song("b")), state.likes)
        assertTrue(stored.isEmpty())
        assertTrue(state.toggle(song("b")))
        assertEquals("b:one", stored.single().single().songKey)
        assertFalse(state.toggle(song("b")))
        assertTrue("b:one" in state.cloudKeys)
        assertTrue(stored.last().isEmpty())
        state.toggle(song("local"))
        state.sync(state.beginSync(resetAll = true), emptyList()) { error("无需云同步") }
        assertEquals("local:one", state.likes.single().songKey)
    }

    @Test
    fun mixedLegacyLikesCanBeSelectedAndUndoneWithoutRestoringOtherAccounts() {
        val old = listOf(song("local"), song("old"), song("other"))
        val first = AccountLibraryState(null, old) { stored.add(it) }
        assertEquals(listOf(song("local")), first.likes)
        assertEquals(old.drop(1), first.recoverable)
        first.restoreSelection(setOf(song("old").songKey))
        assertEquals(old.take(2), first.local)
        first.restoreSelection(emptySet())
        first.toggle(song("local"))
        val restarted = AccountLibraryState(stored.last(), old) { error("不可自动写入") }
        assertTrue(restarted.likes.isEmpty())
        assertEquals(old.drop(1), restarted.recoverable)
    }

    @Test
    fun distinguishesDeniedEmptyAndSingleSourceRetry() = runBlocking {
        val accounts = listOf(account("a"), account("b"), account("c"))
        state.sync(state.beginSync(), accounts) { source ->
            when (source) {
                "a" -> AccountLibrary(null, null, restricted = true)
                "b" -> AccountLibrary(emptyList(), emptyList())
                else -> null
            }
        }
        assertTrue(state.messages.getValue("a").contains("权限"))
        assertTrue(state.messages.getValue("b").contains("为空"))
        assertTrue(state.messages.getValue("c").contains("失败"))
        state.sync(state.beginSync(), accounts, "c") { data(it) }
        assertTrue(state.messages.getValue("a").contains("权限"))
        assertEquals("c", state.playlists.single().sourceId)
    }

    @Test(expected = CancellationException::class)
    fun cancellationDoesNotBecomeAnEmptyLibrary() {
        runBlocking {
            state.sync(state.beginSync(), listOf(account("a"))) { throw CancellationException() }
        }
    }

    @Test
    fun publishLikesOnlyAfterAllSourcesAndRetryOneFailure() = runBlocking {
        val accounts = listOf(account("a"), account("b"))
        val waitForB = CompletableDeferred<Unit>()
        val started = CompletableDeferred<Unit>()
        val job = launch {
            state.sync(state.beginSync(), accounts) { source ->
                if (source == "a") data(source) else {
                    started.complete(Unit)
                    waitForB.await()
                    null
                }
            }
        }
        started.await()
        assertTrue(state.likes.isEmpty())
        assertEquals("a", state.playlists.single().sourceId)
        waitForB.complete(Unit)
        job.join()
        assertEquals(setOf("b"), state.failures)
        assertEquals(1, state.listing.total)
        state.sync(state.beginSync(), accounts, "b") { data(it, "another") }
        assertFalse(state.failed)
        assertEquals(2, state.listing.total)
        var saved = ""
        state.saveSort = { saved = it.name }
        state.select(dev.codaomni.shared.LikeSort.TITLE)
        assertEquals("TITLE", saved)
        assertEquals("another", state.listing.visible().first().title)
    }

    @Test
    fun playlistSummaryIsPublishedBeforeLikesAndSurvivesMissingFullLibrary() = runBlocking {
        state.sync(state.beginSync(), listOf(account("a")), summary = { data(it).playlists }) {
            assertEquals(data("a").playlists, state.playlists)
            assertTrue(state.likes.isEmpty())
            null
        }
        assertEquals(data("a").playlists, state.playlists)
        assertTrue(state.failed)
    }
}
