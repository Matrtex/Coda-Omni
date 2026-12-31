// 真实 Media3 在播跳播隔离测试：多频非静音 PCM 核验、快速连续跳 A->B->C 与 AAC-LC(含 elst) MediaCodec 真解码。
package dev.codaomni.android.playback

import android.os.SystemClock
import android.util.Log
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.IsolatedBridge
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmInit
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.withIsolatedForegroundPlayback
import dev.codaomni.android.playback.SegmentedSignalSupport.RecordingAudioSinkObserver
import dev.codaomni.android.playback.SegmentedSignalSupport.synthMultiFreqAacFmp4
import dev.codaomni.android.playback.SegmentedSignalSupport.synthTonePcmFragment
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale
import java.util.concurrent.atomic.AtomicLong

class SegmentedWhilePlayingSeekTest {
    companion object {
        internal const val TAG = "CodaSeekAudit"
        internal const val RATE_HZ = 48_000
        internal const val PART_FRAMES = 65_536
        internal val PART_FREQS = listOf(440.0, 880.0, 1320.0, 1760.0)

        internal fun buildPlaylist(measured: Set<Int>, count: Int = 4, estSec: Double = 1.370): String {
            val exactSec = PART_FRAMES.toDouble() / RATE_HZ.toDouble()
            return buildString {
                append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n")
                append("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                for (i in 0 until count) {
                    val d = if (i in measured) exactSec else estSec
                    append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", d, i))
                }
                append("#EXT-X-ENDLIST\n")
            }
        }

        internal fun synthMultiFreqPcmSegments(): List<ByteArray> =
            PART_FREQS.mapIndexed { i, freq ->
                synthTonePcmFragment(i + 1, i.toLong() * PART_FRAMES.toLong(), PART_FRAMES, RATE_HZ, freq)
            }
    }

    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun whilePlayingSeekStopsOldAudioPromptlyAndOutputsTargetFrequency() = runBlocking {
        val init = synthPcmInit(RATE_HZ)
        val segs = synthMultiFreqPcmSegments()
        val tProbeNs = AtomicLong(0L)
        val tGetTargetNs = AtomicLong(0L)
        val srv = IsolatedBridge(
            ticket = "a1".repeat(16),
            playlist = { m -> buildPlaylist(m) },
            initBytes = init,
            segment = { method, i ->
                if (method == "HEAD" && i == 2) {
                    tProbeNs.compareAndSet(0L, SystemClock.elapsedRealtimeNanos())
                    Thread.sleep(380L)
                } else if (method == "GET" && i == 2) {
                    tGetTargetNs.compareAndSet(0L, SystemClock.elapsedRealtimeNanos())
                }
                200 to (null to segs[i])
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "wp-seek-pcm", srv) { _, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Pair<Long, Long>>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) {
                            ended.complete(ctrl.duration to ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("wp_pcm", "demo", "在播跳播PCM", durationMs = 5475L)), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val playing = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 180L }
                            val srcChunks = obs.pcmChunks.count { it.dominantHz == 440.0 }
                            if (playing && srcChunks >= 3) break
                            delay(20)
                        }
                    }
                    val tReqNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { coord.seekTo(2800L) }
                    val (endDur, endPos) = withTimeout(12_000L) { ended.await() }
                    assertNull("在播跳播不应报错: ${err?.message}", err)

                    val commitFlush = obs.lifecycle.firstOrNull {
                        (it.event == "FLUSH" || it.event == "RESET") && it.elapsedNs > tProbeNs.get()
                    }
                    val tCommitNs = commitFlush?.elapsedNs ?: tGetTargetNs.get()
                    val firstNewChunk = obs.pcmChunks.firstOrNull { it.elapsedNs > tCommitNs && it.rms > 150.0 }
                    val quiescePause = obs.lifecycle.firstOrNull {
                        (it.event == "QUIESCE_PAUSE" || it.event == "PAUSE") && it.elapsedNs >= tReqNs && it.elapsedNs < tCommitNs
                    }
                    val graceNs = 30_000_000L
                    val writtenDuringWait = obs.pcmChunks.filter { it.elapsedNs > tReqNs + graceNs && it.elapsedNs < tCommitNs }
                    val waitFrames = writtenDuringWait.sumOf { it.frameCount }
                    val posDuringWait = obs.positions.filter { it.elapsedNs > tReqNs + graceNs && it.elapsedNs < tCommitNs }
                    val bufferedAdvanceMs = if (posDuringWait.size >= 2) {
                        (posDuringWait.last().positionUs - posDuringWait.first().positionUs) / 1000L
                    } else 0L
                    val postCommitChunks = obs.pcmChunks.filter { it.elapsedNs > tCommitNs && it.rms > 150.0 }
                    val postCommitOld440 = postCommitChunks.count { it.dominantHz == 440.0 }
                    val postCommitTarget1320 = postCommitChunks.count { it.dominantHz == 1320.0 }

                    Log.i(
                        TAG,
                        "PCM_SEEK probe_ms=${(tProbeNs.get() - tReqNs) / 1_000_000} " +
                            "pause_ms=${quiescePause?.let { (it.elapsedNs - tReqNs) / 1_000_000 } ?: -1} " +
                            "commit_ms=${(tCommitNs - tReqNs) / 1_000_000} " +
                            "first_new_ms=${firstNewChunk?.let { (it.elapsedNs - tReqNs) / 1_000_000 } ?: -1} " +
                            "first_new_hz=${firstNewChunk?.dominantHz ?: 0.0} " +
                            "wait_chunks=${writtenDuringWait.size} wait_frames=$waitFrames " +
                            "buffered_advance_ms=$bufferedAdvanceMs pos_samples=${posDuringWait.size} " +
                            "post_old440=$postCommitOld440 post_target1320=$postCommitTarget1320 " +
                            "end_dur=$endDur end_pos=$endPos",
                    )

                    assertTrue("等待期应及时停止旧输出 QUIESCE_PAUSE", quiescePause != null)
                    assertEquals("等待期（宽限 30ms 后）不得继续新写入旧片 PCM", 0, waitFrames)
                    assertTrue("已缓冲 AudioTrack 进度在等待期应冻结而非继续推进: advance=$bufferedAdvanceMs", bufferedAdvanceMs <= 40L)
                    assertTrue("提交后首帧应为目标片 1320Hz: got=${firstNewChunk?.dominantHz}", firstNewChunk?.dominantHz == 1320.0)
                    assertEquals("提交后不得残留旧片 440Hz 输出", 0, postCommitOld440)
                    assertTrue("提交后应稳定输出目标片 1320Hz", postCommitTarget1320 >= 3)
                    assertEquals(5461L, endDur)
                    assertEquals(5461L, endPos)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            SegmentedAudioSink.observer = null
            srv.close()
        }
    }

    @Test
    fun rapidConsecutiveSeeksABCCommitOnlyLatestAndAvoidRepeatedTrackBuilds() = runBlocking {
        // 将 A(seg/40=880Hz)、B(seg/42=1320Hz)、C(seg/44=1760Hz) 放在 50s 预缓冲窗口之外，确保不会在跳播前被预取。
        val partCount = 45
        val init = synthPcmInit(RATE_HZ)
        val srv = IsolatedBridge(
            ticket = "a2".repeat(16),
            playlist = { m -> buildPlaylist(m, count = partCount) },
            initBytes = init,
            segment = { method, i ->
                if (method == "HEAD") Thread.sleep(220L)
                val freq = when {
                    i >= 44 -> 1760.0
                    i >= 42 -> 1320.0
                    i >= 40 -> 880.0
                    else -> 440.0
                }
                200 to (null to synthTonePcmFragment(i + 1, i.toLong() * PART_FRAMES.toLong(), PART_FRAMES, RATE_HZ, freq))
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "wp-seek-abc", srv) { _, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Long>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) ended.complete(ctrl.currentPosition)
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("wp_abc", "demo", "快速连续跳ABC")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 150L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 2) break
                            delay(20)
                        }
                    }
                    val tReqANs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { coord.seekTo(55_000L) } // A -> seg/40 (880Hz)
                    delay(50)
                    withContext(Dispatchers.Main) { coord.seekTo(57_800L) } // B -> seg/42 (1320Hz)
                    delay(50)
                    withContext(Dispatchers.Main) { coord.seekTo(60_500L) } // C -> seg/44 (1760Hz)

                    val endPos = withTimeout(12_000L) { ended.await() }
                    assertNull("连续跳 ABC 不应报错: ${err?.message}", err)

                    val afterA = obs.pcmChunks.filter { it.elapsedNs > tReqANs + 30_000_000L && it.rms > 150.0 }
                    val leaked880 = afterA.count { it.dominantHz == 880.0 }
                    val leaked1320 = afterA.count { it.dominantHz == 1320.0 }
                    val target1760 = afterA.count { it.dominantHz == 1760.0 }
                    val flushesAfterA = obs.lifecycle.count { (it.event == "FLUSH" || it.event == "RESET") && it.elapsedNs > tReqANs }
                    val getA = srv.countRequests("GET", "/seg/40.m4s")
                    val getB = srv.countRequests("GET", "/seg/42.m4s")
                    val getC = srv.countRequests("GET", "/seg/44.m4s")
                    Log.i(
                        TAG,
                        "ABC_SEEK getA=$getA getB=$getB getC=$getC " +
                            "leak880=$leaked880 leak1320=$leaked1320 target1760=$target1760 " +
                            "flushes=$flushesAfterA end=$endPos",
                    )
                    assertEquals("中间目标 A(seg/40) 不得被提交拉取", 0, getA)
                    assertEquals("中间目标 B(seg/42) 不得被提交拉取", 0, getB)
                    assertTrue("最终目标 C(seg/44) 应拉取并播放", getC >= 1)
                    assertEquals("不得输出已取消的 A(880Hz)", 0, leaked880)
                    assertEquals("不得输出已取消的 B(1320Hz)", 0, leaked1320)
                    assertTrue("应输出最终目标 C(1760Hz)", target1760 >= 3)
                    assertTrue("快速连续跳仅提交最终代次，避免逐次反复建轨: flushes=$flushesAfterA", flushesAfterA in 1..2)
                    assertTrue("终态位置应覆盖最终目标 C: end=$endPos", endPos >= 61_400L)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            SegmentedAudioSink.observer = null
            srv.close()
        }
    }

    @Test
    fun compressedAacLcWhilePlayingSeekDecodesThroughMediaCodecWithTargetFrequency() = runBlocking {
        val aac = synthMultiFreqAacFmp4(rateHz = RATE_HZ, segmentFreqsHz = PART_FREQS, auPerPart = 64, elstMediaTime = null)
        runAacWhilePlayingSeekCase(
            tag = "AAC_SEEK",
            ticket = "a8".repeat(16),
            dirName = "wp-seek-aac",
            aac = aac,
        )
    }

    @Test
    fun compressedAacLcWithElstEditListWhilePlayingSeekDecodesThroughMediaCodec() = runBlocking {
        val aac = synthMultiFreqAacFmp4(rateHz = RATE_HZ, segmentFreqsHz = PART_FREQS, auPerPart = 64, elstMediaTime = 1024)
        runAacWhilePlayingSeekCase(
            tag = "AAC_ELST_SEEK",
            ticket = "a9".repeat(16),
            dirName = "wp-seek-aac-elst",
            aac = aac,
        )
    }

    private suspend fun runAacWhilePlayingSeekCase(
        tag: String,
        ticket: String,
        dirName: String,
        aac: SegmentedMedia3TestSupport.CompressedAacStream,
    ) {
        val tProbeNs = AtomicLong(0L)
        val tGetTargetNs = AtomicLong(0L)
        val srv = IsolatedBridge(
            ticket = ticket,
            playlist = { m -> buildPlaylist(m) },
            initBytes = aac.initBytes,
            segment = { method, i ->
                if (method == "HEAD" && i == 2) {
                    tProbeNs.compareAndSet(0L, SystemClock.elapsedRealtimeNanos())
                    Thread.sleep(340L)
                } else if (method == "GET" && i == 2) {
                    tGetTargetNs.compareAndSet(0L, SystemClock.elapsedRealtimeNanos())
                }
                200 to (null to aac.segments[i])
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, dirName, srv) { _, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Pair<Long, Long>>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) {
                            ended.complete(ctrl.duration to ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel(dirName, "demo", tag, durationMs = 5475L)), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 180L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 3) break
                            delay(20)
                        }
                    }
                    val tReqNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { coord.seekTo(2800L) }
                    withTimeout(12_000L) {
                        while (!ended.isCompleted && err == null) delay(25)
                    }
                    val commitFlush = obs.lifecycle.firstOrNull {
                        (it.event == "FLUSH" || it.event == "RESET") && it.elapsedNs > tProbeNs.get()
                    }
                    val tCommitNs = commitFlush?.elapsedNs ?: tGetTargetNs.get()
                    val quiescePause = obs.lifecycle.firstOrNull {
                        (it.event == "QUIESCE_PAUSE" || it.event == "PAUSE") && it.elapsedNs >= tReqNs && it.elapsedNs < tCommitNs
                    }
                    val waitFrames = obs.pcmChunks
                        .filter { it.elapsedNs > tReqNs + 30_000_000L && it.elapsedNs < tCommitNs }
                        .sumOf { it.frameCount }
                    val posDuringWait = obs.positions.filter { it.elapsedNs > tReqNs + 30_000_000L && it.elapsedNs < tCommitNs }
                    val bufferedAdvanceMs = if (posDuringWait.size >= 2) {
                        (posDuringWait.last().positionUs - posDuringWait.first().positionUs) / 1000L
                    } else 0L
                    val postChunks = obs.pcmChunks.filter { it.elapsedNs > tCommitNs && it.rms > 150.0 }
                    val postTotalFrames = obs.pcmChunks.filter { it.elapsedNs > tCommitNs }.sumOf { it.frameCount }
                    val firstNewHz = postChunks.firstOrNull()?.dominantHz ?: 0.0
                    val postOld440 = postChunks.count { it.dominantHz == 440.0 }
                    val postTarget1320 = postChunks.count { it.dominantHz == 1320.0 }
                    val postTail1760 = postChunks.count { it.dominantHz == 1760.0 }
                    val endPair = if (ended.isCompleted) ended.await() else (-1L to -1L)
                    val deltaFrames = err?.let { classifyPlaybackError(it).deltaFrames }
                    Log.i(
                        TAG,
                        "$tag probe_ms=${(tProbeNs.get() - tReqNs) / 1_000_000} " +
                            "pause_ms=${quiescePause?.let { (it.elapsedNs - tReqNs) / 1_000_000 } ?: -1} " +
                            "commit_ms=${(tCommitNs - tReqNs) / 1_000_000} " +
                            "wait_frames=$waitFrames buffered_advance_ms=$bufferedAdvanceMs " +
                            "first_new_hz=$firstNewHz post_frames=$postTotalFrames " +
                            "post_old440=$postOld440 post_target1320=$postTarget1320 post_tail1760=$postTail1760 " +
                            "end_dur=${endPair.first} end_pos=${endPair.second} delta=$deltaFrames err=${err?.message}",
                    )
                    assertNull("$tag 在播跳播不应报错: ${err?.message}", err)
                    assertTrue("$tag 等待期应及时停止旧输出", quiescePause != null)
                    assertEquals("$tag 等待期不得继续写入旧片 PCM", 0, waitFrames)
                    assertTrue("$tag 等待期已缓冲进度应冻结: advance=$bufferedAdvanceMs", bufferedAdvanceMs <= 40L)
                    assertEquals("$tag 提交后不得残留旧片 440Hz", 0, postOld440)
                    assertEquals("$tag 提交后首帧应为目标片 1320Hz", 1320.0, firstNewHz, 0.1)
                    assertTrue("$tag 应经真实 MediaCodec 输出目标片 1320Hz", postTarget1320 >= 3)
                    assertEquals(5461L, endPair.first)
                    assertEquals(5461L, endPair.second)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            SegmentedAudioSink.observer = null
            srv.close()
        }
    }
}
