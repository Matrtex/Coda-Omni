// 在播跳播单元回归：静默止旧、连续跳 A->B->C 单次提交、等待期暂停/停止/无效跳播与压缩编码整包跳过校验。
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
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedWhilePlayingSeekUnitTest {
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    @Before
    fun setUp() {
        PlayedAudioCache.initialize(context)
    }

    @After
    fun tearDown() {
        resetOemBridge()
    }

    private fun buildPlaylist(measured: Set<Int>, count: Int = 5): String = buildString {
        append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
        append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
        for (i in 0 until count) {
            val dur = if (i in measured) 65536.0 / 48000.0 else 1.370
            append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
        }
        append("#EXT-X-ENDLIST\n")
    }

    @Test
    fun pauseAndStopDuringSlowSeekWaitLockIntentAndPreventMisResume() {
        val headEntered = CountDownLatch(1)
        val releaseHead = CountDownLatch(1)
        val server = LoopbackBridgeServer(
            ticket = "e1".repeat(16),
            onPlaylist = { buildPlaylist(it) },
            onInit = { synthInit(48000) },
            onSegment = { method, index, _ ->
                if (method == "HEAD" && index == 3) {
                    headEntered.countDown()
                    releaseHead.await(5, TimeUnit.SECONDS)
                }
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 16, 16))
            },
        )
        val dir = createTempDirectory("app-wp-pause-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("wp_u1", "demo", "等待期暂停单测")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            assertTrue(harness.player.playWhenReady)

            // 发起在播跳播并确认 AudioSink 立刻进入静默止旧态。
            coordinator.seekTo(4200L)
            assertTrue(harness.activeManifest.seekQuiesced.get())
            assertEquals(Player.STATE_BUFFERING, harness.player.playbackState)
            assertFalse(harness.player.isPlaying)
            assertTrue(headEntered.await(3, TimeUnit.SECONDS))

            // 等待期间用户暂停：提交后必须保持暂停态，绝不恢复播放。
            harness.player.pause()
            assertFalse(harness.player.playWhenReady)
            releaseHead.countDown()
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || err != null }
            assertNull(err)
            assertFalse(harness.activeManifest.seekQuiesced.get())
            assertFalse("等待期暂停后提交不得恢复 playWhenReady", harness.player.playWhenReady)
            assertFalse("等待期暂停后提交不得进入 isPlaying", harness.player.isPlaying)

            // 无效负位置跳播不得改变状态或位置。
            val beforePos = harness.player.currentPosition
            harness.player.seekTo(-100L)
            coordinator.seekTo(-100L)
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(beforePos, harness.player.currentPosition)
            assertFalse(harness.player.playWhenReady)

            // stop 后发起跳播不得唤醒播放器重新 prepare。
            harness.player.stop()
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(Player.STATE_IDLE, harness.player.playbackState)
            harness.player.seekTo(1000L)
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(Player.STATE_IDLE, harness.player.playbackState)
            assertFalse(harness.activeManifest.seekQuiesced.get())
        } finally {
            releaseHead.countDown()
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun compressedSeekPacketAlignmentAcceptsExactAuDiscardAndRejectsRealTruncation() = runBlocking {
        val timeline = requireNotNull(
            SegmentTimeline.fromSeconds(DoubleArray(4) { 65536.0 / 48000.0 }, remeasure = true),
        )
        val server = LoopbackBridgeServer(
            ticket = "e2".repeat(16),
            onPlaylist = { timeline.toHlsPlaylist() },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 16, 16)) },
        )
        val dir = createTempDirectory("app-wp-align-").toFile()
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        try {
            assertTrue(bridge.checkHealth())
            val resolved = requireNotNull(bridge.resolveAudioFull(SongModel("align_aac", "demo", "AAC对齐")))
            val manifestUrl = resolved.url
            // 场景 1：AAC-LC (1024 帧/AU) 片内跳播 2800ms -> seekSkipFrames=3328 (3*1024+256)，MediaCodec 整包丢弃 4096 帧 -> 精确 delta=-768。
            val okSession = SegmentedStreamSession(manifestUrl)
            okSession.onManifestLoaded(timeline)
            okSession.onAudioConfigured(48000, 1)
            val point = timeline.locate(2800L, 48000)
            assertEquals(2, point.index)
            assertEquals(3328L, point.skipFrames)
            val gen = okSession.nextSeekGeneration()
            assertTrue(okSession.applySeekResult(gen, ResolvedSegmentSeek(timeline, point, 5461L, 2800L), 2800L))
            okSession.onAudioSamplesConsumed(126_976L, 1024)
            okSession.onSegmentReadComplete(3)
            val endDur = verifySegmentedTerminal(okSession, 5461L)
            assertEquals(5461L, endDur)

            // 场景 2：少解码 1 个完整 AU（delta=-1792）必须严格判定为 FrameMismatch 失败。
            val truncSession = SegmentedStreamSession(manifestUrl)
            truncSession.onManifestLoaded(timeline)
            truncSession.onAudioConfigured(48000, 1)
            val gen2 = truncSession.nextSeekGeneration()
            assertTrue(truncSession.applySeekResult(gen2, ResolvedSegmentSeek(timeline, point, 5461L, 2800L), 2800L))
            truncSession.onAudioSamplesConsumed(126_976L - 1024L, 1024)
            truncSession.onSegmentReadComplete(3)
            try {
                verifySegmentedTerminal(truncSession, 5461L)
                fail("真实缺失 1 个 AU 必须抛出 FrameMismatch")
            } catch (e: StreamResourceException) {
                assertEquals(PlaybackStage.Decode, e.stage)
                assertEquals(PlaybackReason.FrameMismatch, e.reason)
                assertEquals(-1792L, e.deltaFrames)
            }
            bridge.releaseStream(manifestUrl)
        } finally {
            server.close()
            dir.deleteRecursively()
        }
    }
}
