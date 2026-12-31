// 真实 Media3 隔离进阶测试：离线 AAC 走 MediaCodec 解码、切曲取消、高估回填不倒退与 API 35 拒焦产品行为。
package dev.codaomni.android.playback

import androidx.lifecycle.Lifecycle
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.IsolatedBridge
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.connectController
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.newSequenceCoordinator
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthCompressedAacFmp4
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmFragment
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmInit
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.withIsolatedForegroundPlayback
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.MemoryDirectStorage
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class SegmentedMedia3AdvancedIsolatedTest {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun compressedAacSampleDecodesThroughRealMediaCodecAdvancesAudioTrackAndEnds() = runBlocking {
        val aac = synthCompressedAacFmp4(rateHz = 48_000, partCount = 2, auPerPart = 48)
        val srv = IsolatedBridge(
            ticket = "66".repeat(16),
            playlist = { m ->
                val d0 = aac.framesPerSegment.toDouble() / aac.sampleRateHz.toDouble()
                val d1 = if (1 in m) d0 else 1.020
                String.format(
                    Locale.US,
                    "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                        "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                        "#EXTINF:%.9f,\nseg/0.m4s\n#EXTINF:%.9f,\nseg/1.m4s\n#EXT-X-ENDLIST\n",
                    d0,
                    d1,
                )
            },
            initBytes = aac.initBytes,
            segment = { _, i -> 200 to (null to aac.segments[i]) },
        )
        try {
            withIsolatedForegroundPlayback(context, "aac-mediacodec", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("aac_codec", "demo", "AAC真解码", durationMs = 2044L)), 0)
                }
                try {
                    var sawPlaying = false
                    var maxMidPosition = 0L
                    withTimeout(10_000L) {
                        while (!ended.isCompleted && err == null) {
                            withContext(Dispatchers.Main) {
                                if (ctrl.isPlaying) {
                                    sawPlaying = true
                                    maxMidPosition = maxOf(maxMidPosition, ctrl.currentPosition)
                                }
                            }
                            delay(40)
                        }
                    }
                    assertNull("AAC MediaCodec 播放不应报错: ${err?.message}", err)
                    val (endDur, endPos) = ended.await()
                    assertTrue("应进入真实 isPlaying 播放态", sawPlaying)
                    assertTrue("AudioTrack 播放位置应真实推进: maxMid=$maxMidPosition", maxMidPosition > 0L)
                    assertEquals(2048L, endDur)
                    assertEquals(2048L, endPos)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun qualitySwitchCancellationPropagatesAndNewTrackCompletesCleanly() = runBlocking {
        val init = synthPcmInit(48_000)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val ticketA = "71".repeat(16)
        val ticketCand = "72".repeat(16)
        val ticketB = "73".repeat(16)
        val candFetchEntered = CountDownLatch(1)
        val srv = IsolatedBridge(
            ticket = ticketA,
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> 200 to (null to seg0) },
            resolvePayload = { baseUrl, req ->
                val id = req.optJSONObject("song")?.optString("id").orEmpty()
                val quality = req.optString("quality")
                val tk = when {
                    quality == "lossless" -> ticketCand
                    id == "songB" -> ticketB
                    else -> ticketA
                }
                val path = "/api/proxy/stream/$tk/index.m3u8"
                JSONObject()
                    .put("format", "fmp4-hls")
                    .put("mimeType", "application/x-mpegURL")
                    .put("url", baseUrl + path)
                    .put("proxiedUrl", path)
                    .put("quality", quality.ifBlank { "hq" })
                    .put("actualQuality", quality.ifBlank { "hq" })
                    .put("qualityLabel", if (quality == "lossless") "无损" else "HQ")
                    .put("sourceName", "Demo")
                    .put(
                        "qualities",
                        JSONArray()
                            .put(JSONObject().put("id", "hq").put("label", "HQ").put("available", true).put("selectable", true))
                            .put(JSONObject().put("id", "lossless").put("label", "无损").put("available", true).put("selectable", true)),
                    )
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "switch-cancel", srv) { _, ctrl, _, coord, _ ->
                val origSwitch = OemPlaybackBridge.switchStream
                var switchCancelled = false
                OemPlaybackBridge.switchStream = { _, _, _ ->
                    candFetchEntered.countDown()
                    try {
                        kotlinx.coroutines.awaitCancellation()
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        switchCancelled = true
                        throw e
                    }
                }
                val songA = SongModel("songA", "demo", "曲目A")
                val songB = SongModel("songB", "demo", "曲目B")
                val endedB = CompletableDeferred<Long>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && coord.currentSong?.id == "songB" && !endedB.isCompleted) {
                            endedB.complete(ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                try {
                    withContext(Dispatchers.Main) {
                        ctrl.addListener(spy)
                        coord.playSongList(listOf(songA, songB), 0)
                    }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            coord.isResolvingTrack || coord.availableQualities.none { it.id == "lossless" } ||
                                ctrl.playbackState != Player.STATE_READY
                        }) delay(25)
                    }
                    // 暂停曲目 A 避免 1.024s 短曲在 160ms 防抖期先播完自动切歌，确保切档协程真正进入 switchStream。
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.switchQuality("lossless")
                    }
                    assertTrue("切档应进入 switchStream", candFetchEntered.await(5, TimeUnit.SECONDS))

                    // 切到曲目 B，取消 songA 的切档协程并释放候选流票据。
                    withContext(Dispatchers.Main) { coord.playSongList(listOf(songA, songB), 1) }
                    val posB = withTimeout(10_000L) { endedB.await() }
                    assertNull(err)
                    assertTrue("切档协程必须传播 CancellationException", switchCancelled)
                    assertFalse("旧曲取消不得向新曲弹失败提示", coord.toastMessage?.contains("切换失败") == true)
                    withTimeout(5_000L) {
                        while (srv.deletedTickets.none { it.contains(ticketCand) }) delay(25)
                    }
                    assertFalse(srv.deletedTickets.any { it.contains(ticketB) })
                    assertEquals("songB", coord.currentSong?.id)
                    assertEquals(1024L, posB)
                } finally {
                    OemPlaybackBridge.switchStream = origSwitch
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun postCommitOverestimateBackfillNeverRegressesPosition() = runBlocking {
        val init = synthPcmInit(48_000)
        val segs = Array(5) { i -> synthPcmFragment(i + 1, i.toLong() * 65_536L, 65_536) }
        val seg0Started = CountDownLatch(1)
        val releaseSeg0 = CountDownLatch(1)
        val srv = IsolatedBridge(
            ticket = "88".repeat(16),
            playlist = { m ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n")
                    append("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 5) {
                        val d = if (i in m) 65_536.0 / 48_000.0 else 1.370
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", d, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            initBytes = init,
            segment = { method, i ->
                if (method == "GET" && i == 0) {
                    seg0Started.countDown()
                    releaseSeg0.await(3, TimeUnit.SECONDS)
                }
                200 to (null to segs[i])
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "backfill-over", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("bf_over", "demo", "高估回填不倒跳", durationMs = 6845L)), 0)
                }
                try {
                    assertTrue(seg0Started.await(5, TimeUnit.SECONDS))
                    // 冷跳 6000ms -> 仅探测第 4 片，提交总长 6840ms（真实全测为 6826ms）。
                    withContext(Dispatchers.Main) { coord.seekTo(6000L) }
                    releaseSeg0.countDown()
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            ctrl.duration != 6840L || ctrl.playbackState != Player.STATE_READY
                        }) delay(25)
                    }
                    // 提交后后台完成前缀 1..3 回填（清单总长缩至 6826ms），持续采样直至终态。
                    var maxPos = withContext(Dispatchers.Main) { ctrl.currentPosition }
                    var backfilled = false
                    withTimeout(10_000L) {
                        while (!ended.isCompleted && err == null) {
                            withContext(Dispatchers.Main) {
                                val pos = ctrl.currentPosition
                                val dur = ctrl.duration
                                assertTrue("提交后回填不得倒跳: prev=$maxPos cur=$pos", pos >= maxPos)
                                assertTrue("总长不得短于进度: dur=$dur pos=$pos", dur >= pos)
                                maxPos = pos
                                if (!backfilled && pos >= 6200L) {
                                    srv.measured.addAll(listOf(1, 2, 3))
                                    backfilled = true
                                }
                            }
                            delay(25)
                        }
                    }
                    assertNull("回填后不应误报帧数不符: ${err?.message}", err)
                    val (endDur, endPos) = ended.await()
                    assertTrue(backfilled)
                    assertTrue("终态不得倒跳: max=$maxPos end=$endPos", endPos >= maxPos)
                    assertTrue("终态总长不得短于终态位置: dur=$endDur pos=$endPos", endDur >= endPos)
                } finally {
                    releaseSeg0.countDown()
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun focusDenialDoesNotMisreportBadStreamOrAutoSkipAndBackgroundContinuationCompletes() = runBlocking {
        val init = synthPcmInit(48_000)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val srv = IsolatedBridge(
            ticket = "99".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> 200 to (null to seg0) },
        )
        val tempDir = File(context.cacheDir, "isolated-focus-denial").apply { deleteRecursively(); mkdirs() }
        // 阶段 A：无前台 Activity 直接调 play()，复现 API 35 AS.HardeningEnforcer 拒焦，核验真实产品兜底。
        val (ctrlBg, futureBg) = connectController(context)
        val scopeBg = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val bridgeBg = BridgeApiClient(initialBaseUrl = srv.baseUrl, storage = MemoryDirectStorage(tempDir))
        val coordBg = newSequenceCoordinator(bridgeBg, scopeBg, ctrlBg)
        val listenerBg = createCoordinatorPlayerListener(coordBg, bridgeBg, ctrlBg)
        var bgError: PlaybackException? = null
        val spyBg = object : Player.Listener {
            override fun onPlayerError(error: PlaybackException) { bgError = error }
        }
        try {
            assertTrue(bridgeBg.checkHealth())
            val songA = SongModel("focusA", "demo", "拒焦曲目A")
            val songB = SongModel("focusB", "demo", "拒焦曲目B")
            val toastIdBefore = withContext(Dispatchers.Main) { coordBg.toastId }
            withContext(Dispatchers.Main) {
                ctrlBg.addListener(listenerBg)
                ctrlBg.addListener(spyBg)
                coordBg.playSongList(listOf(songA, songB), 0)
            }
            withTimeout(10_000L) {
                while (withContext(Dispatchers.Main) { ctrlBg.playbackState != Player.STATE_READY }) delay(25)
            }
            delay(500)
            withContext(Dispatchers.Main) {
                assertNull("拒焦绝不能误报坏流错误", bgError)
                assertNull("拒焦绝不能设置播放器错误", ctrlBg.playerError)
                assertEquals("拒焦绝不能自动切到下一首", "focusA", coordBg.currentSong?.id)
                assertEquals("拒焦绝不能弹坏流/自动切歌提示", toastIdBefore, coordBg.toastId)
                assertFalse("拒焦后不得强抢焦点强行播放", ctrlBg.isPlaying)
                assertFalse("拒焦后 playWhenReady 应保持暂停态", ctrlBg.playWhenReady)
            }
        } finally {
            withContext(Dispatchers.Main) {
                ctrlBg.removeListener(spyBg)
                ctrlBg.removeListener(listenerBg)
                ctrlBg.stop()
                ctrlBg.clearMediaItems()
                MediaController.releaseFuture(futureBg)
            }
            scopeBg.cancel()
            tempDir.deleteRecursively()
            srv.close()
        }

        // 阶段 B：独立票据下正常前台开始播放后退至后台（Lifecycle.State.CREATED），前台媒体服务应继续播至终态。
        val srvFg = IsolatedBridge(
            ticket = "9a".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> 200 to (null to seg0) },
        )
        try {
            withIsolatedForegroundPlayback(context, "fg-to-bg", srvFg) { scenario, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Long>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) {
                            ended.complete(ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("fg_bg", "demo", "前后台续播")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { !ctrl.isPlaying }) delay(25)
                    }
                    // 通过真实 moveTaskToBack(true) 切至后台，避免 ActivityScenario.moveToState(CREATED) 叠加 EmptyActivity 导致 close 等待 45s。
                    var movedToBack = false
                    scenario.onActivity { activity -> movedToBack = activity.moveTaskToBack(true) }
                    assertTrue("前台 Activity 应成功退至后台", movedToBack)
                    withTimeout(5_000L) {
                        while (true) {
                            var stopped = false
                            scenario.onActivity { activity ->
                                stopped = activity.lifecycle.currentState == Lifecycle.State.CREATED
                            }
                            if (stopped) break
                            delay(25)
                        }
                    }
                    val endPos = withTimeout(10_000L) { ended.await() }
                    assertNull("前台起播转后台不应报错: ${err?.message}", err)
                    assertEquals(1024L, endPos)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srvFg.close()
        }
    }
}
