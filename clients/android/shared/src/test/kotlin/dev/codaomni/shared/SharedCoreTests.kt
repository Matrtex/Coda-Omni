// Android 与 Wear OS 共享核心单元测试：覆盖 YRC/TTML 逐字歌词、听歌报告、队列状态机及标准 ServerSocket 端到端 HTTP 联调。

package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread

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
    fun testBridgeApiClientEndToEndWithSocketServer() = runBlocking {
        val serverSocket = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
        val syncedJson = AtomicReference("{\"snapshot\":null}")
        val worker = thread(isDaemon = true) {
            while (!serverSocket.isClosed) {
                val sock = runCatching { serverSocket.accept() }.getOrNull() ?: break
                sock.use { conn ->
                    val parsed = readHttpRequest(conn.getInputStream()) ?: return@use
                    val (method, path, reqBody) = parsed

                    val respJson = when {
                        path == "/api/health" -> "{\"ok\":true}"
                        path == "/api/recommend" -> "{\"tracks\":[{\"id\":\"r1\",\"sourceId\":\"m\",\"title\":\"推荐曲\",\"artists\":[{\"name\":\"测试歌手\"}]}]}"
                        path == "/api/comments" -> "{\"items\":[{\"id\":\"c1\",\"content\":\"评论不错\",\"likedCount\":12,\"user\":{\"nickname\":\"评委\"}}]}"
                        path == "/api/sync" && method == "PUT" -> {
                            syncedJson.set(reqBody)
                            "{\"ok\":true}"
                        }
                        path == "/api/sync" && method == "GET" -> syncedJson.get()
                        else -> "{}"
                    }
                    val bodyBytes = respJson.toByteArray(Charsets.UTF_8)
                    val header = "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: ${bodyBytes.size}\r\nConnection: close\r\n\r\n"
                    conn.getOutputStream().apply {
                        write(header.toByteArray(Charsets.UTF_8))
                        write(bodyBytes)
                        flush()
                    }
                }
            }
        }

        try {
            val client = BridgeApiClient("http://127.0.0.1:${serverSocket.localPort}")
            assertTrue("health 应返回 true", client.checkHealth())
            val rec = client.fetchRecommend()
            assertEquals("推荐曲", rec.firstOrNull()?.title)
            val cmts = client.fetchComments(rec[0])
            assertEquals("评论不错", cmts.firstOrNull()?.content)
            assertTrue("同步推送应返回 true", client.pushSyncSnapshot(rec))
            val pulled = client.pullSyncLikedSongs()
            assertEquals(1, pulled.size)
            assertEquals("推荐曲", pulled[0].title)
        } finally {
            serverSocket.close()
            worker.join(1000)
        }
    }

    // 按纯字节精确解析 HTTP 请求头与 UTF-8 定长 Body，避免 BufferedReader 将字节长度误作字符数读取。
    private fun readHttpRequest(input: InputStream): Triple<String, String, String>? {
        val headerBuf = ByteArrayOutputStream()
        var state = 0
        while (true) {
            val b = input.read()
            if (b == -1) return null
            headerBuf.write(b)
            state = when {
                state == 0 && b == '\r'.code -> 1
                state == 1 && b == '\n'.code -> 2
                state == 2 && b == '\r'.code -> 3
                state == 3 && b == '\n'.code -> 4
                b == '\r'.code -> 1
                else -> 0
            }
            if (state == 4) break
        }
        val headerLines = headerBuf.toByteArray().toString(Charsets.UTF_8).split("\r\n")
        val reqParts = headerLines.firstOrNull()?.split(" ") ?: return null
        val method = reqParts.getOrNull(0) ?: "GET"
        val path = (reqParts.getOrNull(1) ?: "/").substringBefore('?')
        val contentLength = headerLines
            .firstOrNull { it.startsWith("Content-Length:", ignoreCase = true) }
            ?.substringAfter(':')
            ?.trim()
            ?.toIntOrNull()
            ?: 0
        if (contentLength <= 0) return Triple(method, path, "")
        val bodyBytes = ByteArray(contentLength)
        var offset = 0
        while (offset < contentLength) {
            val n = input.read(bodyBytes, offset, contentLength - offset)
            if (n <= 0) break
            offset += n
        }
        return Triple(method, path, String(bodyBytes, 0, offset, Charsets.UTF_8))
    }
}
