// 真实 Media3 在播跳播打断隔离测试：等待期暂停、系统失焦、换曲/停止/无效跳播与 502 clock 失败停止。
package dev.codaomni.android.playback

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.SystemClock
import android.util.Log
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.IsolatedBridge
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmInit
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.withIsolatedForegroundPlayback
import dev.codaomni.android.playback.SegmentedSignalSupport.RecordingAudioSinkObserver
import dev.codaomni.android.playback.SegmentedSignalSupport.synthTonePcmFragment
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.PART_FRAMES
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.RATE_HZ
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.TAG
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.buildPlaylist
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.synthMultiFreqPcmSegments
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.atomic.AtomicBoolean

class SegmentedWhilePlayingInterruptTest {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun userPauseDuringSeekWaitLocksPausedIntentAndNeverMisResumes() = runBlocking {
        val init = synthPcmInit(RATE_HZ)
        val segs = synthMultiFreqPcmSegments()
        val srv = IsolatedBridge(
            ticket = "a3".repeat(16),
            playlist = { m -> buildPlaylist(m) },
            initBytes = init,
            segment = { method, i ->
                if (method == "HEAD" && i == 2) Thread.sleep(360L)
                200 to (null to segs[i])
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "wp-seek-pause", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("wp_pause", "demo", "等待期暂停")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 150L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 2) break
                            delay(20)
                        }
                    }
                    withContext(Dispatchers.Main) { coord.seekTo(2800L) }
                    delay(80)
                    val tPauseNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { ctrl.pause() }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            ctrl.playbackState != Player.STATE_READY || ctrl.currentPosition < 2700L
                        }) delay(25)
                    }
                    delay(450)
                    val afterPauseChunks = obs.pcmChunks.filter { it.elapsedNs > tPauseNs + 30_000_000L && it.rms > 150.0 }
                    val old440WhilePaused = afterPauseChunks.count { it.dominantHz == 440.0 }
                    val playsWhilePaused = obs.lifecycle.count { it.event == "PLAY" && it.elapsedNs > tPauseNs }
                    val posAfterReady = obs.positions.filter { it.elapsedNs > tPauseNs + 420_000_000L }
                    val posAdvanceMs = if (posAfterReady.size >= 2) {
                        (posAfterReady.last().positionUs - posAfterReady.first().positionUs) / 1000L
                    } else 0L
                    withContext(Dispatchers.Main) {
                        Log.i(
                            TAG,
                            "PAUSE_WAIT pwr=${ctrl.playWhenReady} playing=${ctrl.isPlaying} " +
                                "pos=${ctrl.currentPosition} plays_after_pause=$playsWhilePaused " +
                                "old440=$old440WhilePaused prefill_chunks=${afterPauseChunks.size} pos_advance_ms=$posAdvanceMs",
                        )
                        assertNull(err)
                        assertFalse("等待期暂停后提交不得误恢复 playWhenReady", ctrl.playWhenReady)
                        assertFalse("等待期暂停后提交不得误播放 isPlaying", ctrl.isPlaying)
                        assertEquals("等待期暂停后 AudioSink 不得触发 PLAY", 0, playsWhilePaused)
                        assertEquals("等待期暂停后不得残留旧片 440Hz", 0, old440WhilePaused)
                        assertEquals("等待期暂停后输出进度不得推进", 0L, posAdvanceMs)
                        ctrl.play()
                    }
                    val endPos = withTimeout(10_000L) { ended.await() }
                    assertNull(err)
                    assertTrue("用户显式恢复后应输出目标片 1320Hz", obs.pcmChunks.count { it.dominantHz == 1320.0 } >= 3)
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
    fun audioFocusLossDuringSeekWaitCancelsResumeWithoutStealingFocus() = runBlocking {
        val init = synthPcmInit(RATE_HZ)
        val segs = synthMultiFreqPcmSegments()
        val srv = IsolatedBridge(
            ticket = "a4".repeat(16),
            playlist = { m -> buildPlaylist(m) },
            initBytes = init,
            segment = { method, i ->
                if (method == "HEAD" && i == 2) Thread.sleep(450L)
                200 to (null to segs[i])
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        val competitorLostFocus = AtomicBoolean(false)
        val focusReq = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setOnAudioFocusChangeListener { change ->
                if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                    competitorLostFocus.set(true)
                }
            }
            .build()
        var focusGranted = false
        try {
            withIsolatedForegroundPlayback(context, "wp-seek-focus", srv) { _, ctrl, _, coord, _ ->
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                val songs = listOf(
                    SongModel("focus_seek_a", "demo", "失焦曲目A"),
                    SongModel("focus_seek_b", "demo", "失焦曲目B"),
                )
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(songs, 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 150L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 2) break
                            delay(20)
                        }
                    }
                    withContext(Dispatchers.Main) { coord.seekTo(2800L) }
                    delay(100)
                    val grantRes = audioManager.requestAudioFocus(focusReq)
                    focusGranted = grantRes == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
                    assertTrue("竞争方应成功抢占系统音频焦点: res=$grantRes", focusGranted)
                    val tLossNs = SystemClock.elapsedRealtimeNanos()

                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            ctrl.playbackState != Player.STATE_READY || ctrl.currentPosition < 2700L
                        }) delay(25)
                    }
                    delay(500)
                    val afterLossChunks = obs.pcmChunks.filter { it.elapsedNs > tLossNs + 30_000_000L && it.rms > 150.0 }
                    val old440AfterLoss = afterLossChunks.count { it.dominantHz == 440.0 }
                    val playsAfterLoss = obs.lifecycle.count { it.event == "PLAY" && it.elapsedNs > tLossNs }
                    val posAfterLoss = obs.positions.filter { it.elapsedNs > tLossNs + 420_000_000L }
                    val posAdvanceMs = if (posAfterLoss.size >= 2) {
                        (posAfterLoss.last().positionUs - posAfterLoss.first().positionUs) / 1000L
                    } else 0L
                    withContext(Dispatchers.Main) {
                        Log.i(
                            TAG,
                            "FOCUS_LOSS pwr=${ctrl.playWhenReady} playing=${ctrl.isPlaying} " +
                                "competitor_lost=${competitorLostFocus.get()} plays_after_loss=$playsAfterLoss " +
                                "old440=$old440AfterLoss prefill_chunks=${afterLossChunks.size} pos_advance_ms=$posAdvanceMs " +
                                "song=${coord.currentSong?.id}",
                        )
                        assertNull("失焦后不得误报播放器错误", err)
                        assertFalse("失焦后提交不得反抢竞争方焦点", competitorLostFocus.get())
                        assertFalse("失焦后提交不得误恢复 playWhenReady", ctrl.playWhenReady)
                        assertFalse("失焦后提交不得误播放 isPlaying", ctrl.isPlaying)
                        assertEquals("失焦后 AudioSink 不得触发 PLAY", 0, playsAfterLoss)
                        assertEquals("失焦后不得残留旧片 440Hz", 0, old440AfterLoss)
                        assertEquals("失焦后输出进度不得推进", 0L, posAdvanceMs)
                        assertEquals("失焦后不得自动切到下一首", "focus_seek_a", coord.currentSong?.id)
                    }
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            if (focusGranted) audioManager.abandonAudioFocusRequest(focusReq)
            SegmentedAudioSink.observer = null
            srv.close()
        }
    }

    @Test
    fun trackSwitchStopAndInvalidSeekDuringWaitNeverMisPlayOrCorruptNewTrack() = runBlocking {
        val init = synthPcmInit(RATE_HZ)
        val segsA = synthMultiFreqPcmSegments()
        // 曲目 A 设 45 片，将慢跳播目标 seg/42(1320Hz) 置于 50s 预缓冲窗口外，避免旧源顺序预取干扰提交判定。
        val partCountA = 45
        val segB0 = synthTonePcmFragment(1, 0L, PART_FRAMES, RATE_HZ, 1760.0)
        val ticketA1 = "a5".repeat(16)
        val ticketB = "a6".repeat(16)
        val ticketA2 = "aa".repeat(16)
        var resolveACount = 0
        val srvMain = IsolatedBridge(
            ticket = ticketA1,
            playlist = { m -> buildPlaylist(m, count = partCountA) },
            initBytes = init,
            segment = { _, i -> 200 to (null to segsA[i.coerceAtMost(segsA.lastIndex)]) },
            playlistForPath = { path, m ->
                if (path.contains(ticketB)) {
                    "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                        "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                        "#EXTINF:1.365333333,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
                } else {
                    buildPlaylist(m, count = partCountA)
                }
            },
            segmentForPath = { method, path, i ->
                if (path.contains(ticketB)) {
                    200 to (null to segB0)
                } else {
                    if (method == "HEAD" && i == 42) Thread.sleep(420L)
                    val freq = if (i == 42) 1320.0 else 440.0
                    200 to (null to synthTonePcmFragment(i + 1, i.toLong() * PART_FRAMES.toLong(), PART_FRAMES, RATE_HZ, freq))
                }
            },
            resolvePayload = { baseUrl, req ->
                val id = req.optJSONObject("song")?.optString("id").orEmpty()
                val tk = if (id == "wp_b") ticketB else if (++resolveACount == 1) ticketA1 else ticketA2
                val proxied = "/api/proxy/stream/$tk/index.m3u8"
                JSONObject()
                    .put("format", "fmp4-hls")
                    .put("mimeType", "application/x-mpegURL")
                    .put("url", baseUrl + proxied)
                    .put("proxiedUrl", proxied)
                    .put("quality", "hq")
                    .put("actualQuality", "hq")
                    .put("qualityLabel", "HQ")
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "wp-switch-stop", srvMain) { _, ctrl, _, coord, _ ->
                val endedB = CompletableDeferred<Long>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && coord.currentSong?.id == "wp_b" && !endedB.isCompleted) {
                            endedB.complete(ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                val songs = listOf(SongModel("wp_a", "demo", "旧曲A"), SongModel("wp_b", "demo", "新曲B"))
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(songs, 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 180L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 2) break
                            delay(20)
                        }
                    }
                    // 无效负位置 seek（无论经协调器或 MediaController 直调）不得触发重定位、不得静默旧输出、不得跳回 0 或负值。
                    val tInvalidNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) {
                        coord.seekTo(-500L)
                        ctrl.seekTo(-500L)
                    }
                    delay(120)
                    val invalidLifecycle = obs.lifecycle.count {
                        it.elapsedNs >= tInvalidNs &&
                            (it.event == "FLUSH" || it.event == "RESET" || it.event == "QUIESCE_PAUSE")
                    }
                    val (posAfterInvalid, playingAfterInvalid) = withContext(Dispatchers.Main) {
                        ctrl.currentPosition to ctrl.isPlaying
                    }
                    assertEquals("无效负位置 seek 不得触发 AudioSink flush/reset/quiesce", 0, invalidLifecycle)
                    assertTrue("无效负位置 seek 不得中断播放", playingAfterInvalid)
                    assertTrue("无效负位置 seek 不得跳回 0 或负值: after=$posAfterInvalid", posAfterInvalid >= 100L)

                    // 发起慢跳播后在等待期切曲到 B，旧曲迟到响应不得覆盖 B。
                    withContext(Dispatchers.Main) { coord.seekTo(57_800L) }
                    delay(80)
                    withContext(Dispatchers.Main) { coord.playSongList(songs, 1) }
                    val endPosB = withTimeout(10_000L) { endedB.await() }
                    assertNull(err)
                    assertEquals("wp_b", coord.currentSong?.id)
                    assertEquals(1365L, endPosB)
                    assertTrue("新曲 B 应输出 1760Hz", obs.pcmChunks.count { it.dominantHz == 1760.0 } >= 3)
                    assertEquals("旧曲 A 取消的 seg/42 不得被提交拉取", 0, srvMain.countRequests("GET", "/seg/42.m4s"))
                    assertEquals("旧曲 A 取消的 1320Hz 不得泄漏输出", 0, obs.pcmChunks.count { it.dominantHz == 1320.0 })

                    // 重新播放 A，发起慢跳播后在等待期调用 stop()，旧响应不得误恢复播放。
                    withContext(Dispatchers.Main) { coord.playSongList(songs, 0) }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { !ctrl.isPlaying || ctrl.currentPosition < 120L }) delay(20)
                    }
                    withContext(Dispatchers.Main) { coord.seekTo(57_800L) }
                    delay(80)
                    val tStopNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { ctrl.stop() }
                    delay(600)
                    val pcmAfterStop = obs.pcmChunks.count { it.elapsedNs > tStopNs + 30_000_000L && it.rms > 150.0 }
                    withContext(Dispatchers.Main) {
                        assertEquals("stop 后应保持 STATE_IDLE", Player.STATE_IDLE, ctrl.playbackState)
                        assertFalse("stop 后不得误恢复播放", ctrl.isPlaying)
                        assertEquals("stop 后不得再写入 PCM", 0, pcmAfterStop)
                    }
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            SegmentedAudioSink.observer = null
            srvMain.close()
        }
    }

    @Test
    fun seekFailure502ClockStopsOldAudioAndDoesNotResumeOrBlindRetry() = runBlocking {
        val init = synthPcmInit(RATE_HZ)
        val segs = synthMultiFreqPcmSegments()
        val srv = IsolatedBridge(
            ticket = "a7".repeat(16),
            playlist = { m -> buildPlaylist(m) },
            initBytes = init,
            segment = { method, i ->
                if (method == "HEAD" && i == 2) {
                    Thread.sleep(260L)
                    502 to ("clock" to null)
                } else {
                    200 to (null to segs[i])
                }
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "wp-seek-502", srv) { _, ctrl, _, coord, _ ->
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("wp_502", "demo", "在播502失败")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (true) {
                            val ok = withContext(Dispatchers.Main) { ctrl.isPlaying && ctrl.currentPosition >= 150L }
                            if (ok && obs.pcmChunks.count { it.dominantHz == 440.0 } >= 2) break
                            delay(20)
                        }
                    }
                    val tReqNs = SystemClock.elapsedRealtimeNanos()
                    withContext(Dispatchers.Main) { coord.seekTo(2800L) }
                    val err = withTimeout(10_000L) { receivedErr.await() }
                    delay(300)
                    val classified = classifyPlaybackError(err)
                    val pcmAfterReq = obs.pcmChunks.count { it.elapsedNs > tReqNs + 30_000_000L && it.rms > 150.0 }
                    assertEquals(PlaybackStage.Duration, classified.stage)
                    assertEquals(PlaybackReason.ClockRejected, classified.reason)
                    assertEquals("确定性 502 clock 不得盲重试", 1, srv.countRequests("HEAD", "/seg/2.m4s"))
                    assertEquals("失败后不得恢复旧片 PCM 写入", 0, pcmAfterReq)
                    withContext(Dispatchers.Main) { assertFalse(ctrl.isPlaying) }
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
