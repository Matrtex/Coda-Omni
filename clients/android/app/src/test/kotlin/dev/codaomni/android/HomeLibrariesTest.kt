// 回归冷启动资料库去重、喜欢列表来源和刷新隔离。

package dev.codaomni.android

import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HomeLibrariesTest {
    private fun playlist(id: String) = PlaylistItemModel(id = id, sourceId = id, name = id)

    @Test
    fun reusesOnlyTheSelectedLibraryAndKeepsPlaylistOrder() = runBlocking {
        val liked = SongModel(id = "one", sourceId = "b", title = "曲目")
        val requests = mutableListOf<String>()
        val result = fetchHomeLibraries(
            sourceIds = listOf("a", "b", "a", "b"),
            likedSourceId = "b",
            fetchPlaylists = {
                requests.add("playlists-$it")
                listOf(playlist(it))
            },
            fetchLocalLibrary = {
                requests.add("library-$it")
                listOf(playlist(it)) to listOf(liked)
            },
        )
        assertEquals(listOf("library-b", "playlists-a"), requests.sorted())
        assertEquals(listOf(playlist("a"), playlist("b")), result.playlists)
        assertEquals(listOf(liked), result.likedSongs)
    }

    @Test
    fun emptyLikesAreLoadedAndNeverReusedByAnotherRefresh() = runBlocking {
        val first = fetchHomeLibraries(listOf("a"), "a", { error("重复请求") }) {
            listOf(playlist(it)) to emptyList()
        }
        assertEquals(emptyList<SongModel>(), first.likedSongs)
        for (source in listOf("b", null)) {
            val next = fetchHomeLibraries(listOf("a"), source, { listOf(playlist(it)) }) {
                error("非目标平台不应读取喜欢列表")
            }
            assertEquals(listOf(playlist("a")), next.playlists)
            assertNull(next.likedSongs)
        }
    }

    @Test
    fun oneFailurePreservesOtherLibrariesAndAllowsLikedFallback() = runBlocking {
        val result = fetchHomeLibraries(listOf("a", "b"), "a", { listOf(playlist(it)) }) {
            error("平台暂时不可用")
        }
        assertEquals(listOf(playlist("b")), result.playlists)
        assertNull(result.likedSongs)
    }

    @Test(expected = CancellationException::class)
    fun cancellationDoesNotBecomeAnEmptyLibrary() {
        runBlocking {
            fetchHomeLibraries(listOf("a"), "a", { emptyList() }) { throw CancellationException() }
        }
    }
}
