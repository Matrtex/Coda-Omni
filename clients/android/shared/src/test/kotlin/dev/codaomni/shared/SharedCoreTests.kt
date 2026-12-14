// Android 与 Wear OS 共享核心单元测试：覆盖 YRC/TTML 逐字歌词、听歌报告、队列状态机及本地 HttpServer 端到端 Bridge 协议联调。

package dev.codaomni.shared

import com.sun.net.httpserver.HttpServer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetSocketAddress

class SharedCoreTests {
    @Test
    fun testFormatDurationAndQuality() {
        assertEquals("0:00", MusicFormatters.formatDuration(0L))
        assertEquals("3:15", MusicFormatters.formatDuration(195_000L))
        assertEquals("1:01:01", MusicFormatters.formatDuration(3_661_000L))
        assertEquals("无损 · 999 kbps", MusicFormatters.formatQualityLabel("lossless", 999_000.0))
        assertEquals("Hi-Res", MusicFormatters.formatQualityLabel("hires"))
    }

    @Test
    fun testLrcYrcTtmlAndCursor() {
        val raw = """
            [00:00.00]作词：测试作词
            [00:01.00]作曲：测试作曲
            [00:05.00]第一句歌词
            [00:10.50]第二句歌词
            [00:16.00]第三句歌词
        """.trimIndent()
        val trans = "[00:05.10]Line One\n[00:10.45]Line Two"

        val parsed = LyricParser.parseLrc(raw, trans, filterMetadata = true)
        assertEquals(3, parsed.size)
        assertEquals("第一句歌词", parsed[0].text)
        assertEquals("Line One", parsed[0].translation)
        assertEquals(-1, LyricParser.findActiveIndex(parsed, 4_000L))
        assertEquals(1, LyricParser.findActiveIndex(parsed, 11_000L))
        assertEquals(1, LyricParser.findActiveIndex(parsed, 10_000L, offsetMs = 600L))

        val yrc = "[1000,2000](1000,500,0)晴(1500,500,0)天"
        val yrcLines = LyricParser.parseAutoDetect(yrc)
        assertEquals(1, yrcLines.size)
        assertEquals(2, yrcLines[0].words.size)
        assertEquals(1, LyricParser.findCursor(yrcLines, 1600L).wordIndex)

        val ttml = """
            <tt><body><div>
            <p begin="00:02.000" end="00:05.000" ttm:agent="v2">
              <span begin="00:02.000" end="00:03.000">星</span><span begin="00:03.000" end="00:05.000">空</span>
              <span ttm:role="x-translation">Starry Sky</span>
              <span ttm:role="x-roman">hoshizora</span>
            </p>
            </div></body></tt>
        """.trimIndent()
        val ttmlLines = LyricParser.parseAutoDetect(ttml)
        assertEquals(1, ttmlLines.size)
        assertEquals("星空", ttmlLines[0].text)
        assertEquals("Starry Sky", ttmlLines[0].translation)
        assertEquals("hoshizora", ttmlLines[0].romanization)
        assertTrue(ttmlLines[0].isSecondaryAgent)
    }

    @Test
    fun testQueueControllerAndListeningReport() {
        val queue = QueueController()
        val songs = listOf(
            SongModel(id = "1", title = "Song A", artistText = "歌手甲"),
            SongModel(id = "2", title = "Song B", artistText = "歌手乙"),
            SongModel(id = "3", title = "Song C", artistText = "歌手甲"),
        )
        queue.setQueue(songs, 0)
        assertEquals("1", queue.currentSong?.id)

        queue.loopMode = LoopMode.REPEAT_ONE
        assertEquals("1", queue.moveNext(manual = false)?.id)
        assertEquals("2", queue.moveNext(manual = true)?.id)

        queue.loopMode = LoopMode.SEQUENCE
        assertEquals("3", queue.moveNext(manual = true)?.id)
        assertNull(queue.moveNext(manual = true))

        queue.loopMode = LoopMode.REPEAT_ALL
        assertEquals("1", queue.moveNext(manual = true)?.id)
        assertNotNull(queue.movePrevious())
        assertEquals("3", queue.currentSong?.id)

        val report = ListeningReportModel.build(
            listOf(
                ListeningRecordModel(songs[0], 1_700_000_000_000L, 120_000L),
                ListeningRecordModel(songs[2], 1_700_000_100_000L, 180_000L),
            ),
        )
        assertEquals(2, report.totalPlays)
        assertEquals(5L, report.totalMinutes)
        assertEquals("歌手甲", report.topArtist)
    }

    @Test
    fun testBridgeApiClientEndToEndWithLocalHttpServer() = runBlocking {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        var syncedJson = "{\"snapshot\":null}"

        server.createContext("/api/health") { ex ->
            val body = "{\"ok\":true}".toByteArray()
            ex.sendResponseHeaders(200, body.size.toLong())
            ex.responseBody.use { it.write(body) }
        }
        server.createContext("/api/recommend") { ex ->
            val body = "{\"tracks\":[{\"id\":\"r1\",\"sourceId\":\"m\",\"title\":\"推荐曲\",\"artists\":[{\"name\":\"测试歌手\"}]}]}".toByteArray()
            ex.sendResponseHeaders(200, body.size.toLong())
            ex.responseBody.use { it.write(body) }
        }
        server.createContext("/api/comments") { ex ->
            val body = "{\"items\":[{\"id\":\"c1\",\"content\":\"评论不错\",\"likedCount\":12,\"user\":{\"nickname\":\"评委\"}}]}".toByteArray()
            ex.sendResponseHeaders(200, body.size.toLong())
            ex.responseBody.use { it.write(body) }
        }
        server.createContext("/api/sync") { ex ->
            val resp = if (ex.requestMethod == "PUT") {
                syncedJson = ex.requestBody.bufferedReader().readText()
                "{\"ok\":true}".toByteArray()
            } else {
                syncedJson.toByteArray()
            }
            ex.sendResponseHeaders(200, resp.size.toLong())
            ex.responseBody.use { it.write(resp) }
        }
        server.start()

        try {
            val client = BridgeApiClient("http://127.0.0.1:${server.address.port}")
            assertTrue(client.checkHealth())
            val rec = client.fetchRecommend()
            assertEquals("推荐曲", rec.firstOrNull()?.title)
            val cmts = client.fetchComments(rec[0])
            assertEquals("评论不错", cmts.firstOrNull()?.content)
            assertTrue(client.pushSyncSnapshot(rec))
            val pulled = client.pullSyncLikedSongs()
            assertEquals(1, pulled.size)
            assertEquals("推荐曲", pulled[0].title)
        } finally {
            server.stop(0)
        }
    }
}
