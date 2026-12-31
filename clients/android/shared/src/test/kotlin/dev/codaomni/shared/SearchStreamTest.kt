// 真实分块 HTTP 回归首批可见性、来源隔离、搜索层级和推荐失败语义。
package dev.codaomni.shared

import java.net.ServerSocket
import kotlin.concurrent.thread
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetSocketAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class SearchStreamTest {
    private fun track(id: String, source: String, title: String) = SongModel(id, source, title)

    @Test
    fun exactBeforePrimaryBeforeOrderWithSeparateDeviceAndLibraryScopes() {
        val online = listOf(
            track("1", "a", "夜色"), track("2", "b", "夜"), track("2", "b", "夜"),
            track("3", "a", "夜"), track("4", "c", "夜"),
        )
        val batch = SearchBundleResult(online, listOf(ArtistItemModel("1", "b", name = "夜")),
            listOf(AlbumItemModel("3", "c", "夜")))
        val file = track("5", "local", "夜").copy(localUri = "content://audio/file")
        val local = listOf(file, file.copy(id = "6", localUri = null), track("7", "d", "夜"))
        val order = mapOf("a" to 1, "b" to 3, "c" to 2)
        val all = batch.ranked("夜", "aggregate", order, "b", local)
        assertEquals(listOf("2", "3", "4", "5", "1"), all.songs.map { it.id })
        val single = batch.ranked("夜", "a", order, "b", local)
        assertEquals(SearchBundleResult(listOf(online[3], online[0])), single)
        assertEquals(local.toSet(), batch.ranked("夜", "library", order, local = local).songs.toSet())
    }

    @Test
    fun fastSourcePublishesBeforeSlowSourceAndDuplicateLinesDoNotMoveRows() = runBlocking {
        val received = CountDownLatch(1)
        val server = ServerSocket()
        server.bind(InetSocketAddress("127.0.0.1", 0))
        val worker = thread(isDaemon = true) {
            repeat(4) {
                server.accept().use { socket ->
                    socket.soTimeout = 4_000
                    val input = socket.getInputStream().bufferedReader(Charsets.ISO_8859_1)
                    val path = input.readLine().split(' ')[1]
                    var length = 0
                    while (true) {
                        val line = input.readLine()
                        if (line.isEmpty()) break
                        if (line.startsWith("Content-Length:", true)) length = line.substringAfter(':').trim().toInt()
                    }
                    repeat(length) { input.read() }
                    val writer = socket.getOutputStream().bufferedWriter()
                    writer.write("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                    when (path) {
                        "/api/health" -> writer.appendLine("""{"ok":true}""")
                        "/api/aggregate/search/stream" -> {
                            val fast = """{"sourceId":"fast","order":8,"songs":[{"id":"1","title":"声"}]}"""
                            writer.appendLine(fast)
                            writer.flush()
                            if (!received.await(3, TimeUnit.SECONDS)) return@use
                            writer.appendLine("malformed")
                            writer.appendLine(fast)
                            writer.appendLine("""{"sourceId":"slow","order":2,"songs":[{"id":"1","title":"声"},{"id":"x","sourceId":"other","title":"声"}],"artists":[{"id":"s","name":"声"}]}""")
                        }
                        "/api/recommend/stream" -> {
                            writer.appendLine("""{"sourceId":"fast","failed":false,"tracks":[]}""")
                            writer.appendLine("""{"sourceId":"slow","failed":true,"tracks":[]}""")
                        }
                    }
                    writer.flush()
                }
            }
        }
        try {
            val client = BridgeApiClient("http://127.0.0.1:${server.localPort}")
            assertTrue(client.checkHealth())
            val batches = mutableListOf<List<String>>()
            val result = client.aggregateSearchBundleStreaming("声") {
                batches.add(it.songs.map { song -> song.sourceId })
                received.countDown()
            }
            assertEquals(listOf(listOf("fast"), listOf("slow", "fast")), batches)
            assertEquals("slow", result.artists.single().sourceId)
            val single = client.aggregateSearchBundleStreaming("声", "slow") {}
            assertEquals("slow", single.songs.single().sourceId)
            val shelves = client.recommendations(listOf("slow", "fast")).toList()
            assertEquals(RecommendBundleModel(), shelves.first().bundle)
            assertNull(shelves.last().bundle)
        } finally {
            server.close()
            worker.join(1000)
        }
    }

    @Test
    fun invalidRecommendationCannotTurnIntoConfirmedEmpty() {
        fun parse(body: String) = parseRecommendation(JSONObject(body), "a") { null }
        assertNull(parse("{}"))
        assertNull(parse("""{"tracks":[{}]}"""))
        assertNull(parse("""{"failed":true,"tracks":[]}"""))
        assertEquals(RecommendBundleModel(), parse("""{"tracks":[]}"""))
    }

    @Test
    fun slowPrimarySourceReranksAheadOfFastLowPrioritySourceAcrossAllShelves() {
        val lowFast = SearchBundleResult(
            songs = listOf(SongModel("low-1", "zeta", "蓝专", "陶喆", "David Tao")),
            artists = listOf(ArtistItemModel("low-a", "zeta", name = "陶喆")),
            albums = listOf(AlbumItemModel("low-al", "zeta", "David Tao", artistName = "陶喆")),
        )
        val primarySlow = SearchBundleResult(
            songs = listOf(SongModel("pri-1", "alpha", "蓝专", "陶喆", "David Tao")),
            artists = listOf(ArtistItemModel("pri-a", "alpha", name = "陶喆")),
            albums = listOf(AlbumItemModel("pri-al", "alpha", "David Tao", artistName = "陶喆")),
        )
        val order = mapOf("alpha" to 0, "beta" to 1, "zeta" to 2)
        val firstBatch = lowFast.ranked("陶喆", "aggregate", order, primary = "alpha")
        assertEquals(listOf("zeta"), firstBatch.songs.map { it.sourceId })
        val merged = (firstBatch + primarySlow).ranked("陶喆", "aggregate", order, primary = "alpha")
        assertEquals(listOf("alpha", "zeta"), merged.songs.map { it.sourceId })
        assertEquals(listOf("alpha", "zeta"), merged.artists.map { it.sourceId })
        assertEquals(listOf("alpha", "zeta"), merged.albums.map { it.sourceId })
    }
}
