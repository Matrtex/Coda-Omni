// 增量审计 N-5 回归测试：末片中段短读 Range 206 续传恢复，以及跳过中段、重复、换票、忽略 Range 负例。
package dev.codaomni.android.playback

import android.content.Context
import android.net.Uri
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.test.core.app.ApplicationProvider
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.LoopbackBridgeServer
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.awaitCondition
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.buildHarness
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.resetOemBridge
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.synthFragment
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.synthInit
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SegmentTimeline
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.StreamResourceException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedRangeResumeTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun setUp() {
        PlayedAudioCache.initialize(context)
    }

    @After
    fun tearDown() {
        resetOemBridge()
    }

    private fun twoPartPlaylist(): String =
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
            "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
            "#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"

    private fun parseRangeStart(rangeHeader: String?): Long? =
        rangeHeader?.let { Regex("bytes=(\\d+)-").matchEntire(it)?.groupValues?.get(1)?.toLongOrNull() }

    private fun readAll(source: TicketSource, spec: DataSpec): Int {
        var total = 0
        val buf = ByteArray(1024)
        source.open(spec)
        try {
            while (true) {
                val n = source.read(buf, 0, buf.size)
                if (n == C.RESULT_END_OF_INPUT) break
                total += n
            }
        } finally {
            source.close()
        }
        return total
    }

    @Test
    fun finalSegmentMidShortReadRecoversViaRange206ResumeThroughProductionMedia3() {
        val seg0 = synthFragment(0, 12, 12)
        val seg1 = synthFragment(1, 12, 12)
        val cutAt = seg1.size / 2
        val seenRanges = CopyOnWriteArrayList<String>()
        val server = LoopbackBridgeServer(
            ticket = "d1".repeat(16),
            onPlaylist = { twoPartPlaylist() },
            onInit = { synthInit(48_000) },
            onSegment = { _, _, _ -> error("unused") },
            onSegmentRange = { method, index, attempt, rangeHeader ->
                if (index == 0) {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg0)
                } else if (method == "GET" && attempt == 1) {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg1, truncateBytes = seg1.size - cutAt)
                } else {
                    rangeHeader?.let { seenRanges.add(it) }
                    val start = parseRangeStart(rangeHeader)?.toInt() ?: 0
                    if (rangeHeader != null && start in 1 until seg1.size) {
                        val tail = seg1.copyOfRange(start, seg1.size)
                        LoopbackBridgeServer.SegmentResponse.Partial(
                            bytes = tail,
                            contentRange = "bytes $start-${seg1.size - 1}/${seg1.size}",
                        )
                    } else {
                        LoopbackBridgeServer.SegmentResponse.Ok(seg1)
                    }
                }
            },
        )
        val dir = createTempDirectory("n5-ok-resume-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("n5_ok", "demo", "末片Range续传")), 0)
            awaitCondition(harness.exoPlayer) { ended || err != null }
            assertNull("末片中段短读后 206 续传不应假报 Incomplete: ${err?.message}", err)
            assertTrue(ended)
            assertEquals(2048L, harness.player.duration)
            assertEquals(2048L, harness.player.currentPosition)
            assertTrue("应发出至少一次 Range 续传请求: ranges=$seenRanges", seenRanges.any { it.startsWith("bytes=") })
            assertEquals(2, server.countRequests("GET", "/seg/1.m4s"))
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun finalSegmentRangeResumeRejectsSkippedGapDuplicateAndTicketSwap() = runBlocking {
        val seg1 = synthFragment(1, 12, 12)
        val mid = seg1.size / 2
        val gapStart = mid + 16
        val server = LoopbackBridgeServer(
            ticket = "d2".repeat(16),
            onPlaylist = { twoPartPlaylist() },
            onInit = { synthInit(48_000) },
            onSegment = { _, _, _ -> error("unused") },
            onSegmentRange = { _, _, _, rangeHeader ->
                val start = parseRangeStart(rangeHeader)?.toInt()
                if (start != null && start in 1 until seg1.size) {
                    val tail = seg1.copyOfRange(start, seg1.size)
                    LoopbackBridgeServer.SegmentResponse.Partial(
                        bytes = tail,
                        contentRange = "bytes $start-${seg1.size - 1}/${seg1.size}",
                    )
                } else {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg1)
                }
            },
        )
        val dir = createTempDirectory("n5-negatives-").toFile()
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        try {
            assertTrue(bridge.checkHealth())
            val manifestA = requireNotNull(bridge.resolveAudioFull(SongModel("n5_a", "demo", "票据A"))).url
            val seg1UriA = Uri.parse(manifestA.substringBeforeLast('/') + "/seg/1.m4s")
            val timeline = requireNotNull(SegmentTimeline.parseHlsPlaylist(twoPartPlaylist()))

            // 负例 1：跳过中段缺口（读 [0, mid) 后跳到 [mid+16, L)）绝不能判为完整结束。
            val gapSession = SegmentedStreamSession(manifestA).apply {
                onManifestLoaded(timeline)
                beginInitialRun()
            }
            val src1 = TicketSource(manifestA, gapSession)
            assertEquals(mid, readAll(src1, DataSpec.Builder().setUri(seg1UriA).setPosition(0L).setLength(mid.toLong()).build()))
            assertFalse(gapSession.snapshot().reachedFinalSegmentEnd)
            val srcGap = TicketSource(manifestA, gapSession)
            assertEquals(seg1.size - gapStart, readAll(srcGap, DataSpec.Builder().setUri(seg1UriA).setPosition(gapStart.toLong()).build()))
            assertFalse("跳过中段字节缺口绝不能标记末片完成", gapSession.snapshot().reachedFinalSegmentEnd)

            // 负例 2：重复读取前半段 [0, mid) 两次（累计字节 >= L 但尾部从未消费）绝不能判为完整结束。
            val dupSession = SegmentedStreamSession(manifestA).apply {
                onManifestLoaded(timeline)
                beginInitialRun()
            }
            repeat(2) {
                val dupSrc = TicketSource(manifestA, dupSession)
                assertEquals(mid, readAll(dupSrc, DataSpec.Builder().setUri(seg1UriA).setPosition(0L).setLength(mid.toLong()).build()))
            }
            assertFalse("重复读取前半段绝不能标记末片完成", dupSession.snapshot().reachedFinalSegmentEnd)

            // 负例 3a：代次切换后旧代次续传字节不得继承或标记新代次完成。
            val genSession = SegmentedStreamSession(manifestA).apply {
                onManifestLoaded(timeline)
                beginInitialRun()
            }
            val preSrc = TicketSource(manifestA, genSession)
            assertEquals(mid, readAll(preSrc, DataSpec.Builder().setUri(seg1UriA).setPosition(0L).setLength(mid.toLong()).build()))
            genSession.beginInitialRun()
            val afterGenSrc = TicketSource(manifestA, genSession)
            assertEquals(seg1.size - mid, readAll(afterGenSrc, DataSpec.Builder().setUri(seg1UriA).setPosition(mid.toLong()).build()))
            assertFalse("换代次后仅续传后半段绝不能继承旧代次前半段覆盖", genSession.snapshot().reachedFinalSegmentEnd)

            // 负例 3b：换票/撤销旧票后，旧票续传请求必须直接被拒绝且不标完成。
            val revokeSession = SegmentedStreamSession(manifestA).apply {
                onManifestLoaded(timeline)
                beginInitialRun()
            }
            val beforeRevokeSrc = TicketSource(manifestA, revokeSession)
            assertEquals(mid, readAll(beforeRevokeSrc, DataSpec.Builder().setUri(seg1UriA).setPosition(0L).setLength(mid.toLong()).build()))
            bridge.releaseStream(manifestA)
            val afterRevokeSrc = TicketSource(manifestA, revokeSession)
            try {
                readAll(afterRevokeSrc, DataSpec.Builder().setUri(seg1UriA).setPosition(mid.toLong()).build())
                fail("撤销旧票后的 Range 续传必须被拒绝")
            } catch (e: StreamResourceException) {
                assertEquals(PlaybackStage.Fetch, e.stage)
                assertEquals(PlaybackReason.Rejected, e.reason)
            }
            assertFalse(revokeSession.snapshot().reachedFinalSegmentEnd)
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun serverIgnoringRangeHeaderOrReturningMismatchedContentRangeNeverCompletesResume() {
        val seg0 = synthFragment(0, 12, 12)
        val seg1 = synthFragment(1, 12, 12)
        val cutAt = seg1.size / 2
        // 服务端在尝试 1 短读；尝试 2+ 收到 Range: bytes=cutAt- 时却忽略 Range 返回 200 OK 全量正文。
        val server = LoopbackBridgeServer(
            ticket = "d3".repeat(16),
            onPlaylist = { twoPartPlaylist() },
            onInit = { synthInit(48_000) },
            onSegment = { _, _, _ -> error("unused") },
            onSegmentRange = { method, index, attempt, _ ->
                if (index == 0) {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg0)
                } else if (method == "GET" && attempt == 1) {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg1, truncateBytes = seg1.size - cutAt)
                } else {
                    // 故意忽略 Range，返回 200 OK 全量。
                    LoopbackBridgeServer.SegmentResponse.Ok(seg1)
                }
            },
        )
        val dir = createTempDirectory("n5-ignore-range-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("n5_ign", "demo", "忽略Range负例")), 0)
            awaitCondition(harness.exoPlayer) { ended || err != null }
            assertFalse("服务端忽略 Range 返回 200 时绝不能认作有效续传完播", ended)
            val classified = classifyPlaybackError(requireNotNull(err))
            assertEquals(PlaybackStage.Fetch, classified.stage)
            assertEquals(PlaybackReason.ShortRead, classified.reason)
            assertFalse(harness.sessions.getIfPresent(server.manifestUrl)?.snapshot()?.reachedFinalSegmentEnd == true)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun malformedOrMismatched206ContentRangeIsRejected() = runBlocking {
        val seg1 = synthFragment(1, 12, 12)
        val mid = seg1.size / 2
        var mode = 0
        val server = LoopbackBridgeServer(
            ticket = "d4".repeat(16),
            onPlaylist = { twoPartPlaylist() },
            onInit = { synthInit(48_000) },
            onSegment = { _, _, _ -> error("unused") },
            onSegmentRange = { _, _, _, rangeHeader ->
                if (rangeHeader == null) {
                    LoopbackBridgeServer.SegmentResponse.Ok(seg1)
                } else {
                    val tail = seg1.copyOfRange(mid, seg1.size)
                    when (mode) {
                        0 -> LoopbackBridgeServer.SegmentResponse.Partial(bytes = tail, contentRange = null)
                        1 -> LoopbackBridgeServer.SegmentResponse.Partial(bytes = seg1, contentRange = "bytes 0-${seg1.size - 1}/${seg1.size}")
                        else -> LoopbackBridgeServer.SegmentResponse.Partial(bytes = tail, contentRange = "bytes $mid-${seg1.size - 1}/${seg1.size + 64}")
                    }
                }
            },
        )
        val dir = createTempDirectory("n5-bad-206-").toFile()
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        try {
            assertTrue(bridge.checkHealth())
            val manifest = requireNotNull(bridge.resolveAudioFull(SongModel("n5_bad206", "demo", "错误206"))).url
            val seg1Uri = Uri.parse(manifest.substringBeforeLast('/') + "/seg/1.m4s")
            val timeline = requireNotNull(SegmentTimeline.parseHlsPlaylist(twoPartPlaylist()))
            for (m in 0..2) {
                mode = m
                val session = SegmentedStreamSession(manifest).apply {
                    onManifestLoaded(timeline)
                    beginInitialRun()
                }
                val firstSrc = TicketSource(manifest, session)
                assertEquals(mid, readAll(firstSrc, DataSpec.Builder().setUri(seg1Uri).setPosition(0L).setLength(mid.toLong()).build()))
                val badSrc = TicketSource(manifest, session)
                try {
                    readAll(badSrc, DataSpec.Builder().setUri(seg1Uri).setPosition(mid.toLong()).build())
                    fail("mode=$m 的异常 206 Content-Range 必须被拒绝")
                } catch (e: StreamResourceException) {
                    assertEquals(PlaybackStage.Fetch, e.stage)
                    assertEquals(PlaybackReason.ShortRead, e.reason)
                }
                assertFalse("mode=$m 不得标记末片完成", session.snapshot().reachedFinalSegmentEnd)
            }
            bridge.releaseStream(manifest)
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }
}
