// 直接复用 core/native 共享 23 组 CSV 与 silent.mp4，逐条穿透 Android 生产播放器链路验证。
package dev.codaomni.android.playback

import android.content.Context
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.test.core.app.ApplicationProvider
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.LoopbackBridgeServer
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.VectorCase
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.assertExceptionChainClean
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.assertNoTicketLeaked
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.awaitCondition
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.buildHarness
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.loadCases
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.resetOemBridge
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.synthFragment
import dev.codaomni.android.playback.SegmentedPlaybackTestSupport.synthInit
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedCsvVectorsTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun setUp() {
        PlayedAudioCache.initialize(context)
    }

    @After
    fun tearDown() {
        resetOemBridge()
    }

    private fun runCsvCaseThroughProductionMedia3(case: VectorCase) {
        val ticket = "%032x".format(case.id.hashCode().toLong() and 0xffffffffL)
        val stride = case.frames / 4096
        val manifestFetches = AtomicInteger(0)
        val server = LoopbackBridgeServer(
            ticket = ticket,
            onPlaylist = { measured ->
                val fetchNo = manifestFetches.incrementAndGet()
                val dropMarker = case.fault == "Manifest" && fetchNo > 1
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n")
                    if (!dropMarker) append("$REMEASURE_TAG\n")
                    for (i in 0 until case.parts) {
                        val dur = if (case.knownAll || i in measured) {
                            case.partFrames(i).toDouble() / case.rateHz.toDouble()
                        } else {
                            case.estimateMs.toDouble() / 1000.0
                        }
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { if (case.fault == "Init") ByteArray(0) else synthInit(case.rateHz) },
            onSegment = { _, index, _ ->
                val isLast = index + 1 == case.parts
                var packets = case.partFrames(index) / 4096
                if (isLast) {
                    when (case.fault) {
                        "Missing" -> return@LoopbackBridgeServer LoopbackBridgeServer.SegmentResponse.Status(502, "Bad Gateway", "fetch")
                        "Timeout" -> return@LoopbackBridgeServer LoopbackBridgeServer.SegmentResponse.Status(502, "Bad Gateway", "timeout")
                        "Clock" -> return@LoopbackBridgeServer LoopbackBridgeServer.SegmentResponse.Status(502, "Bad Gateway", "clock")
                        "ShortRead" -> return@LoopbackBridgeServer LoopbackBridgeServer.SegmentResponse.Ok(
                            synthFragment(index, stride, packets),
                            truncateBytes = 1,
                        )
                        "FewerFrames" -> packets -= 1
                        "ExtraPacket" -> packets += 1
                    }
                }
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, stride, packets))
            },
        )
        val dir = createTempDirectory("app-csv-${case.id}-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(
            context = context,
            scope = scope,
            lowBuffer = case.seekMs != null,
            failOutput = case.fault == "Output",
        )
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var endedDuration = -1L
        var endedPosition = -1L
        var capturedError: PlaybackException? = null
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED) {
                    ended = true
                    endedDuration = harness.player.duration
                    endedPosition = harness.player.currentPosition
                }
            }
            override fun onPlayerError(error: PlaybackException) {
                capturedError = error
            }
        })
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))

        try {
            val song = SongModel(case.id, "demo", "CSV ${case.id}", durationMs = case.initialMs)
            coordinator.playSongList(listOf(song), 0)

            if (case.seekMs != null) {
                awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || capturedError != null }
                assertNull(case.id, capturedError)
                harness.player.pause()
                if (!case.knownAll) {
                    server.measured.clear()
                    server.measured.add(0)
                }
                coordinator.durationMs = case.initialMs
                coordinator.seekTo(case.seekMs)
                assertEquals(case.id, case.seekMs, coordinator.positionMs)
                awaitCondition(harness.exoPlayer) {
                    harness.player.playbackState in setOf(Player.STATE_READY, Player.STATE_ENDED) || capturedError != null
                }
                val session = requireNotNull(harness.sessions.getIfPresent(server.manifestUrl))
                assertEquals(case.id, case.point, session.lastSeekPoint())
                assertEquals(case.id, case.durationMs, harness.player.duration)
                if (case.id == "last_ms") {
                    assertEquals("last_ms 应保持 2047 而非夹逼至 2044", 2047L, coordinator.positionMs)
                    assertTrue(server.countRequests("HEAD", "/seg/1.m4s") >= 1)
                }
                if (case.id == "reselect") {
                    assertEquals("reselect 应探测第 1 片后改选第 2 片，不下载第 1 片正文", 0, server.countRequests("GET", "/seg/1.m4s"))
                    assertEquals(1, server.countRequests("HEAD", "/seg/1.m4s"))
                    assertEquals(1, server.countRequests("HEAD", "/seg/2.m4s"))
                    assertTrue(server.countRequests("GET", "/seg/2.m4s") >= 1)
                }
                if (case.id == "cold_far") {
                    assertEquals(0, server.countRequests("GET", "/seg/1.m4s"))
                    assertEquals(0, server.countRequests("GET", "/seg/2.m4s"))
                    assertEquals(0, server.countRequests("GET", "/seg/3.m4s"))
                    assertEquals(1, server.countRequests("HEAD", "/seg/4.m4s"))
                }
                if (!ended) harness.player.play()
            }

            val step = if (case.parts > 50) 2_000L else 25L
            val sleep = if (case.parts > 50) 1L else 5L
            awaitCondition(
                harness.exoPlayer,
                timeoutMs = 30_000L,
                stepMs = step,
                sleepMs = sleep,
                diag = { "case=${case.id} state=${harness.player.playbackState} err=$capturedError reqs=${server.requests.size}" },
            ) { ended || capturedError != null }

            if (case.state == "ENDED") {
                assertNull("${case.id} 不应失败: ${capturedError?.message}", capturedError)
                assertTrue(case.id, ended)
                assertEquals(case.id, case.durationMs, endedDuration)
                assertEquals(case.id, case.positionMs, endedPosition)
            } else {
                val err = requireNotNull(capturedError) { "${case.id} 应失败但进入正常结束" }
                val classified = classifyPlaybackError(err)
                assertEquals(case.id, case.stage, classified.stage.name)
                assertEquals(case.id, case.reason, classified.reason.name)
                assertEquals(case.id, case.deltaFrames, classified.deltaFrames)
                assertExceptionChainClean(err, ticket)
                val diag = LocalDiagnostics.export()
                assertTrue(case.id, diag.contains("stage=${case.stage} reason=${case.reason}"))
                assertNoTicketLeaked(ticket, diag, coordinator.toastMessage)

                val lastSuffix = "/seg/${case.parts - 1}.m4s"
                when (case.fault) {
                    "Clock", "Missing", "Timeout" ->
                        assertEquals("${case.id} 确定性 502 不得重试", 1, server.countRequests("GET", lastSuffix))
                    "Init" ->
                        assertEquals("empty_init 不得重试", 1, server.countRequests("GET", "/init.mp4"))
                    "ShortRead" -> {
                        assertEquals(
                            "短读应在有界重试内终止",
                            1 + SegmentLoadErrorPolicy.MAX_TRANSIENT_RETRIES,
                            server.countRequests("GET", lastSuffix),
                        )
                        assertEquals(PlaybackStage.Fetch, classified.stage)
                        assertEquals(PlaybackReason.ShortRead, classified.reason)
                    }
                }
            }
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun all23SharedCsvVectorsThroughProductionAndroidPlaybackPipeline() {
        val cases = loadCases()
        assertEquals(23, cases.size)
        for (case in cases) {
            runCsvCaseThroughProductionMedia3(case)
        }
    }
}
