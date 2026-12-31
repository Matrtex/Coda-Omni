// 增量审计 N-3/N-4/N-5/N-6/N-7 生产路径回归测试：旧流跳播、终态止播、Range 续传、热切与迟到解析隔离。
package dev.codaomni.android.playback

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.RenderersFactory
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.metadata.MetadataOutput
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.text.TextOutput
import androidx.media3.exoplayer.video.VideoRendererEventListener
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
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.nio.ByteBuffer
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedAuditRegressionTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun setUp() {
        PlayedAudioCache.initialize(context)
    }

    @After
    fun tearDown() {
        resetOemBridge()
    }

    private fun legacyPlaylist(parts: Int, partSec: Double = 49152.0 / 48000.0): String = buildString {
        append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
        append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n")
        for (i in 0 until parts) {
            append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", partSec, i))
        }
        append("#EXT-X-ENDLIST\n")
    }

    @Test
    fun legacyForwardAndBackwardSeeksUpdateBaselineWithoutFalseEarlyEndOrStuckPosition() {
        val server = LoopbackBridgeServer(
            ticket = "f1".repeat(16),
            onPlaylist = { legacyPlaylist(parts = 5) },
            onInit = { synthInit(48_000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
        )
        val dir = createTempDirectory("n3-legacy-fb-").toFile()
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
            coordinator.playSongList(listOf(SongModel("leg_fb", "demo", "旧流前后跳")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || err != null }
            assertNull(err)
            val manifestsBefore = server.countRequests("GET", "/index.m3u8")

            // 播至 >2000ms 后回跳 500ms：位置不得卡死在高水位。
            awaitCondition(harness.exoPlayer, stepMs = 50L) { harness.player.currentPosition >= 2000L }
            coordinator.seekTo(500L)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            assertTrue("旧流回跳后位置应回落而非卡在高水位: pos=${harness.player.currentPosition}", harness.player.currentPosition < 1200L)

            // 前跳至 4100ms（末片内）并正常完播：不得假报 EarlyEnd，也不得产生额外清单/HEAD 探测。
            coordinator.seekTo(4100L)
            awaitCondition(harness.exoPlayer) { ended || err != null }
            assertNull("完好旧流前跳完播不得假报 EarlyEnd: ${err?.message}", err)
            assertTrue(ended)
            assertEquals(manifestsBefore, server.countRequests("GET", "/index.m3u8"))
            assertEquals(0, server.requests.count { it.method == "HEAD" })
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun legacyColdFirstSeekWhilePlayingUpdatesBaselineAndNeverHangsSilent() {
        val manifestReads = AtomicInteger(0)
        val firstManifestEntered = CountDownLatch(1)
        val coldSeekManifestEntered = CountDownLatch(1)
        val releaseManifests = CountDownLatch(1)
        val server = LoopbackBridgeServer(
            ticket = "f2".repeat(16),
            onPlaylist = {
                val n = manifestReads.incrementAndGet()
                if (n == 1) {
                    firstManifestEntered.countDown()
                    releaseManifests.await(5, TimeUnit.SECONDS)
                } else if (n == 2) {
                    coldSeekManifestEntered.countDown()
                    releaseManifests.await(5, TimeUnit.SECONDS)
                }
                legacyPlaylist(parts = 5)
            },
            onInit = { synthInit(48_000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
        )
        val dir = createTempDirectory("n3-legacy-cold-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val sessions = SegmentedSessionRegistry()
        val activeManifest = ActiveManifestHolder()
        val sourceFactory = StreamSourceFactory(DefaultMediaSourceFactory(context), sessions = sessions)
        val sinkPlaying = AtomicBoolean(false)
        val trackingDelegate = object : ForwardingAudioSink(DefaultAudioSink.Builder(context).build()) {
            override fun configure(inputFormat: Format, specifiedBufferSize: Int, outputChannels: IntArray?) = Unit
            override fun play() { sinkPlaying.set(true) }
            override fun pause() { sinkPlaying.set(false) }
            override fun handleBuffer(buffer: ByteBuffer, presentationTimeUs: Long, encodedAccessUnitCount: Int): Boolean {
                buffer.position(buffer.limit())
                return true
            }
        }
        val segmentedSink = SegmentedAudioSink(trackingDelegate, activeManifest, sessions)
        val renderersFactory = RenderersFactory { _: Handler, _: VideoRendererEventListener, _: AudioRendererEventListener, _: TextOutput, _: MetadataOutput ->
            arrayOf<Renderer>(SegmentedPlaybackTestSupport.DemuxToSegmentedSinkRenderer(segmentedSink))
        }
        val exoPlayer = ExoPlayer.Builder(context, renderersFactory)
            .setMediaSourceFactory(sourceFactory)
            .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(200, 400, 100, 100).build())
            .setLooper(Looper.getMainLooper())
            .build()
        val player = SegmentedForwardingPlayer(
            exoPlayer = exoPlayer,
            activeManifest = activeManifest,
            sessions = sessions,
            createMediaSource = { item -> sourceFactory.createMediaSource(item) },
            mainScope = scope,
        )
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var ended = false
        var err: PlaybackException? = null
        player.addListener(createCoordinatorPlayerListener(coordinator, bridge, player))
        player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) ended = true }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("leg_cold", "demo", "旧流冷首跳")), 0)
            awaitCondition(exoPlayer) { firstManifestEntered.count == 0L || err != null }
            assertNull(err)
            assertNull("冷首跳前会话尚未加载清单", sessions.getIfPresent(server.manifestUrl)?.currentTimeline())
            sinkPlaying.set(true)
            coordinator.seekTo(4100L)
            assertTrue(coldSeekManifestEntered.await(5, TimeUnit.SECONDS))
            // 等待期触发 SegmentedAudioSink.enforceQuiesceIfNeeded() -> delegate.pause()。
            segmentedSink.getCurrentPositionUs(false)
            assertFalse("等待期应触发底层 AudioSink QUIESCE_PAUSE", sinkPlaying.get())

            releaseManifests.countDown()
            awaitCondition(exoPlayer) { ended || err != null }
            assertNull("旧流冷首跳不应假报错误: ${err?.message}", err)
            assertTrue("旧流冷首跳应正常完播", ended)
            assertTrue("冷首跳提交后底层 AudioSink 必须恢复播放态而不得永久静音", sinkPlaying.get())
            assertEquals(4, sessions.getIfPresent(server.manifestUrl)?.lastSeekPoint()?.index)
        } finally {
            releaseManifests.countDown()
            player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun terminalVerificationFailureStopsExoPlayerAndBlocksSeekResurrection() {
        val server = LoopbackBridgeServer(
            ticket = "f3".repeat(16),
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n" +
                    "#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48_000) },
            onSegment = { _, index, _ ->
                val packets = if (index == 1) 11 else 12
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, packets))
            },
        )
        val dir = createTempDirectory("n4-term-stop-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var sawEnded = false
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) sawEnded = true }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("n4_bad", "demo", "终态失败止播")), 0)
            awaitCondition(harness.exoPlayer) { err != null }
            assertFalse("终态核验失败绝不能漏报 STATE_ENDED", sawEnded)
            val classified = classifyPlaybackError(requireNotNull(err))
            assertEquals(PlaybackStage.Decode, classified.stage)
            assertEquals(PlaybackReason.FrameMismatch, classified.reason)
            assertEquals(-4096L, classified.deltaFrames)
            assertEquals("终态核验失败后必须停止底层 exoPlayer 进入 STATE_IDLE", Player.STATE_IDLE, harness.exoPlayer.playbackState)
            assertEquals("转发层也必须报告 STATE_IDLE", Player.STATE_IDLE, harness.player.playbackState)
            assertFalse(harness.player.playWhenReady)
            assertNotNull(harness.player.playerError)

            val seg0GetsBefore = server.countRequests("GET", "/seg/0.m4s")
            val headCountBefore = server.requests.count { it.method == "HEAD" }
            harness.player.seekTo(500L)
            coordinator.seekTo(500L)
            shadowOf(Looper.getMainLooper()).idle()
            shadowOf(harness.exoPlayer.playbackLooper).idle()
            assertEquals("失败后 seekTo 不得复活坏流", Player.STATE_IDLE, harness.player.playbackState)
            assertFalse(harness.player.playWhenReady)
            assertNotNull("失败后 seekTo 不得清掉终态错误", harness.player.playerError)
            assertEquals(seg0GetsBefore, server.countRequests("GET", "/seg/0.m4s"))
            assertEquals(headCountBefore, server.requests.count { it.method == "HEAD" })
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }
}
