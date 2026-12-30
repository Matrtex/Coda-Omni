// 分段播放边界回归：旧宿主无标志、瞬态恢复、未知前缀低估回填、提交后高估回填不倒跳与提交前原目标重选。
package dev.codaomni.android.playback

import android.content.Context
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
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
import dev.codaomni.shared.SeekPoint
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
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedEdgeCasesTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun setUp() {
        PlayedAudioCache.initialize(context)
    }

    @After
    fun tearDown() {
        resetOemBridge()
    }

    @Test
    fun legacyHostWithoutRemeasureTagSkipsExtraRefreshAndPreservesEarlyEndGuard() {
        val server = LoopbackBridgeServer(
            ticket = "c".repeat(32),
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n" +
                    "#EXT-X-TARGETDURATION:4\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n" +
                    "#EXTINF:2.000000000,\nseg/0.m4s\n#EXTINF:2.000000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 1)) },
        )
        val dir = createTempDirectory("app-legacy-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        val coordinator = PlaybackCoordinator(bridge, scope).apply { boundPlayer = harness.player }
        var capturedError: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) { capturedError = error }
        })
        try {
            runBlocking { assertTrue(bridge.checkHealth()) }
            coordinator.playSongList(listOf(SongModel("legacy", "demo", "旧宿主")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || capturedError != null }
            val manifestBeforeSeek = server.countRequests("GET", "/index.m3u8")
            harness.player.pause()
            coordinator.seekTo(500L)
            shadowOf(Looper.getMainLooper()).idle()
            shadowOf(harness.exoPlayer.playbackLooper).idle()
            assertEquals(manifestBeforeSeek, server.countRequests("GET", "/index.m3u8"))
            assertEquals(0, server.requests.count { it.method == "HEAD" })

            harness.player.play()
            awaitCondition(harness.exoPlayer) { capturedError != null }
            val classified = classifyPlaybackError(requireNotNull(capturedError))
            assertEquals(PlaybackStage.Duration, classified.stage)
            assertEquals(PlaybackReason.EarlyEnd, classified.reason)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun transientErrorRecoversWithinBoundAndUnderestimateBackfillDoesNotFailSuffix() {
        val headAttempts = AtomicInteger(0)
        val server = LoopbackBridgeServer(
            ticket = "d".repeat(32),
            onPlaylist = { measured ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 5) {
                        val dur = if (i in measured) 49152.0 / 48000.0 else 1.020
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { synthInit(48000) },
            onSegment = { method, index, _ ->
                if (method == "HEAD" && index == 4 && headAttempts.incrementAndGet() == 1) {
                    return@LoopbackBridgeServer LoopbackBridgeServer.SegmentResponse.Status(504, "Gateway Timeout")
                }
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12))
            },
        )
        val dir = createTempDirectory("app-backfill-under-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var capturedError: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { capturedError = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("bf_under", "demo", "低估回填")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            harness.player.pause()
            server.measured.clear()
            server.measured.add(0)
            coordinator.seekTo(4600L)
            awaitCondition(harness.exoPlayer) {
                harness.player.playbackState == Player.STATE_READY || capturedError != null
            }
            assertNull(capturedError)
            assertEquals("瞬态 504 应通过 1 次有界重试恢复", 2, server.countRequests("HEAD", "/seg/4.m4s"))
            assertEquals(SeekPoint(4, 24768), harness.sessions.getIfPresent(server.manifestUrl)?.lastSeekPoint())
            assertEquals("未知前缀不冒充精确", 5108L, harness.player.duration)

            server.measured.addAll(listOf(1, 2, 3))
            harness.player.play()
            awaitCondition(harness.exoPlayer) { ended || capturedError != null }
            assertNull(capturedError)
            assertTrue(ended)
            assertEquals(5120L, harness.player.duration)
            assertEquals(5120L, harness.player.currentPosition)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun overestimateBackfillAfterCommitNeverJumpsPositionBackwards() {
        val server = LoopbackBridgeServer(
            ticket = "7".repeat(32),
            onPlaylist = { measured ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 5) {
                        val dur = if (i in measured) 65536.0 / 48000.0 else 1.370
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 16, 16)) },
        )
        val dir = createTempDirectory("app-backfill-over-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var capturedError: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { capturedError = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("bf_over", "demo", "高估回填不倒跳")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            harness.player.pause()
            server.measured.clear()
            server.measured.add(0)

            // 仅测第 4 片时总长 6840ms（真实全测为 6826ms），跳播 6000ms 并提交。
            coordinator.seekTo(6000L)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || capturedError != null }
            assertNull(capturedError)
            assertEquals(6840L, harness.player.duration)

            // 提交后推进播放并实时观测进度，期间后台完成前缀 1..3 片回填（清单总长缩至 6826ms）。
            harness.player.play()
            var maxObservedPos = harness.player.currentPosition
            var backfilled = false
            awaitCondition(harness.exoPlayer, stepMs = 50L) {
                val curPos = harness.player.currentPosition
                assertTrue("提交后回填不得导致进度倒跳: prev=$maxObservedPos cur=$curPos", curPos >= maxObservedPos)
                maxObservedPos = curPos
                assertTrue("总时长不得短于当前进度: dur=${harness.player.duration} pos=$curPos", harness.player.duration >= curPos)
                if (!backfilled && curPos >= 6830L) {
                    server.measured.addAll(listOf(1, 2, 3))
                    backfilled = true
                }
                ended || capturedError != null
            }
            assertNull(capturedError)
            assertTrue(ended)
            assertTrue("回填后终态位置不得倒跳: max=$maxObservedPos end=${harness.player.currentPosition}",
                harness.player.currentPosition >= maxObservedPos)
            assertTrue(harness.player.duration >= harness.player.currentPosition)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun preCommitManifestShiftReselectsByOriginalTargetBeforeCommit() {
        val shiftedBeforePrepare = AtomicBoolean(false)
        val manifestReads = AtomicInteger(0)
        val shiftServer = LoopbackBridgeServer(
            ticket = "6".repeat(32),
            onPlaylist = { measured ->
                val count = manifestReads.incrementAndGet()
                // 1: 初始打开, 2: resolveSegmentedSeek 首刷, 3: HEAD seg/4 后复刷, 4: Media3 prepare 拉清单（提交前漂移）
                if (count == 4) shiftedBeforePrepare.set(true)
                val effective = if (shiftedBeforePrepare.get()) measured + setOf(1, 2, 3) else measured
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 5) {
                        val dur = if (i in effective) 49152.0 / 48000.0 else 1.020
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
        )
        val dir = createTempDirectory("app-precommit-reselect-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = shiftServer.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var capturedError: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { capturedError = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("precommit", "demo", "提交前重选")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            harness.player.pause()
            shiftServer.measured.clear()
            shiftServer.measured.add(0)

            // 4090ms 在未测前缀下（ends[3]=4084）初选第 4 片；提交前清单回填后（ends[3]=4096）必须按原目标重选为第 3 片。
            coordinator.seekTo(4090L)
            awaitCondition(harness.exoPlayer) {
                (shiftedBeforePrepare.get() && harness.player.playbackState == Player.STATE_READY &&
                    harness.sessions.getIfPresent(shiftServer.manifestUrl)?.lastSeekPoint()?.index == 3) ||
                    capturedError != null
            }
            assertNull(capturedError)
            assertTrue(shiftedBeforePrepare.get())
            val point = requireNotNull(harness.sessions.getIfPresent(shiftServer.manifestUrl)?.lastSeekPoint())
            assertEquals("提交前应按原目标 4090ms 重选到第 3 片", 3, point.index)
            assertEquals(48864L, point.skipFrames)
            assertTrue(shiftServer.countRequests("HEAD", "/seg/4.m4s") >= 1)
            assertTrue(shiftServer.countRequests("HEAD", "/seg/3.m4s") >= 1)

            harness.player.play()
            awaitCondition(harness.exoPlayer) { ended || capturedError != null }
            assertNull("重选后播至终态不应触发 FrameMismatch", capturedError)
            assertTrue(ended)
            assertEquals(5120L, harness.player.duration)
            assertEquals(5120L, harness.player.currentPosition)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            shiftServer.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun forwardingListenerPropagatesIsPlayingAndSinkFlushClearsStalePreSeekSamples() {
        val server = LoopbackBridgeServer(
            ticket = "5".repeat(32),
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
        )
        val dir = createTempDirectory("app-listener-flush-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var sawIsPlayingCallback = false
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (isPlaying) sawIsPlayingCallback = true
            }
        })
        try {
            coordinator.playSongList(listOf(SongModel("lp", "demo", "回调转发")), 0)
            awaitCondition(harness.exoPlayer) { sawIsPlayingCallback && coordinator.isPlaying }
            assertTrue("SegmentedForwardingPlayer 必须转发 onIsPlayingChanged", sawIsPlayingCallback)

            val session = requireNotNull(harness.sessions.getIfPresent(server.manifestUrl))
            val tl = requireNotNull(session.currentTimeline())
            val gen = session.nextSeekGeneration()
            assertTrue(session.applySeekResult(gen, ResolvedSegmentSeek(tl, SeekPoint(0, 0L), 1024L, 0L), 0L))
            session.onAudioSamplesConsumed(480L, 480)
            assertEquals(480L, session.snapshot().decodedPcmSamples)
            session.onAudioSinkFlushed()
            assertEquals("提交前 AudioSink.flush 必须清零旧源残留采样", 0L, session.snapshot().decodedPcmSamples)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }
}
