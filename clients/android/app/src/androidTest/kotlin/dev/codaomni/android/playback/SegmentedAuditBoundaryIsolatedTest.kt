// 真实 API 35 Media3/MediaCodec 增量审计边界隔离测试：覆盖 N-1/N-3/N-4/N-5/N-6/N-7 实机行为。
package dev.codaomni.android.playback

import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.IsolatedBridge
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmFragment
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmInit
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.withIsolatedForegroundPlayback
import dev.codaomni.android.playback.SegmentedSignalSupport.RecordingAudioSinkObserver
import dev.codaomni.android.playback.SegmentedSignalSupport.synthMultiFreqAacFmp4
import dev.codaomni.android.playback.SegmentedSignalSupport.synthTonePcmFragment
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.PART_FRAMES
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.PART_FREQS
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.RATE_HZ
import dev.codaomni.android.playback.SegmentedWhilePlayingSeekTest.Companion.buildPlaylist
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
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

class SegmentedAuditBoundaryIsolatedTest {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun aacRemZero1536MissingOneAuFailsAndStopsPlayerBlockingSeekResurrection() = runBlocking {
        // N-1 + N-4：48kHz AAC-LC 4片，末片真实缺失 1 个完整 AU（63 AU 而非 64 AU），清单声明 64 AU；
        // 片内跳播 1536ms（rem==0）必须报 FrameMismatch(-1024)、进入 STATE_IDLE 且拒绝 seekTo 复活。
        val full = synthMultiFreqAacFmp4(rateHz = RATE_HZ, segmentFreqsHz = PART_FREQS, auPerPart = 64)
        val shortTail = synthMultiFreqAacFmp4(rateHz = RATE_HZ, segmentFreqsHz = listOf(1760.0), auPerPart = 63)
        // 重写末片 tfdt 对齐到第 3 片起点（3 * 65536 = 196608）并保持 seqNo = 4。
        val tailBytes = shortTail.segments[0].copyOf()
        assertEquals("tfdt", String(tailBytes, 56, 4, Charsets.US_ASCII))
        java.nio.ByteBuffer.wrap(tailBytes).apply {
            putInt(20, 4)
            putLong(64, 3L * PART_FRAMES.toLong())
        }
        val srv = IsolatedBridge(
            ticket = "b1".repeat(16),
            playlist = { m -> buildPlaylist(m, count = 4) },
            initBytes = full.initBytes,
            segment = { _, i ->
                val data = if (i == 3) tailBytes else full.segments[i]
                200 to (null to data)
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "n1-n4-aac-1536", srv) { _, ctrl, _, coord, _ ->
                var sawEnded = false
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED) sawEnded = true
                    }
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("n1_n4", "demo", "AAC1536缺包止播")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { !ctrl.isPlaying || ctrl.currentPosition < 120L }) delay(25)
                    }
                    withContext(Dispatchers.Main) { coord.seekTo(1536L) }
                    val err = withTimeout(12_000L) { receivedErr.await() }
                    val classified = classifyPlaybackError(err)
                    assertFalse("终态核验失败绝不能漏报 STATE_ENDED", sawEnded)
                    assertEquals(PlaybackStage.Decode, classified.stage)
                    assertEquals(PlaybackReason.FrameMismatch, classified.reason)
                    assertEquals(-1024L, classified.deltaFrames)
                    withContext(Dispatchers.Main) {
                        assertEquals(Player.STATE_IDLE, ctrl.playbackState)
                        assertFalse(ctrl.playWhenReady)
                        assertNotNull(ctrl.playerError)
                    }
                    val getsBefore = srv.countRequests("GET", "/seg/0.m4s")
                    withContext(Dispatchers.Main) { ctrl.seekTo(500L) }
                    delay(350)
                    withContext(Dispatchers.Main) {
                        assertEquals("终态失败后 seekTo 不得复活坏流", Player.STATE_IDLE, ctrl.playbackState)
                        assertFalse(ctrl.playWhenReady)
                    }
                    assertEquals(getsBefore, srv.countRequests("GET", "/seg/0.m4s"))
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun healthyLegacyNoMarkerForwardAndBackwardSeekCompletesWithoutEarlyEnd() = runBlocking {
        // N-3：完好无 #CODA-REMEASURE:1 旧分段流（5片 * 1.024s）回跳不卡死、前跳完播不假报 EarlyEnd。
        val init = synthPcmInit(RATE_HZ)
        val segs = List(5) { i -> synthPcmFragment(i + 1, i.toLong() * 49_152L, 49_152) }
        val srv = IsolatedBridge(
            ticket = "b2".repeat(16),
            playlist = {
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n")
                    append("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n")
                    for (i in 0 until 5) {
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", 49_152.0 / RATE_HZ.toDouble(), i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            initBytes = init,
            segment = { _, i -> 200 to (null to segs[i]) },
        )
        try {
            withIsolatedForegroundPlayback(context, "n3-legacy-fb", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("n3_leg", "demo", "旧流前后跳实机")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { !ctrl.isPlaying || ctrl.currentPosition < 1200L }) delay(25)
                    }
                    withContext(Dispatchers.Main) { coord.seekTo(200L) }
                    withTimeout(5_000L) {
                        while (withContext(Dispatchers.Main) { ctrl.currentPosition >= 900L }) delay(25)
                    }
                    val posAfterBack = withContext(Dispatchers.Main) { ctrl.currentPosition }
                    assertTrue("旧流回跳后位置必须回落: pos=$posAfterBack", posAfterBack < 900L)

                    withContext(Dispatchers.Main) { coord.seekTo(4200L) }
                    val endPos = withTimeout(10_000L) { ended.await() }
                    assertNull("完好旧流前跳完播不得报错: ${err?.message}", err)
                    assertEquals(5120L, endPos)
                    assertEquals(0, srv.requests.count { it.method == "HEAD" })
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun finalSegmentMidShortReadRecoversViaRange206OnRealMedia3() = runBlocking {
        // N-5 正例：末片中段短读后服务端以 206 Partial Content + Content-Range 续传补齐，实机正常完播。
        val init = synthPcmInit(RATE_HZ)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val seg1 = synthPcmFragment(2, 49_152L, 49_152)
        val cutAt = seg1.size / 2
        val seg1Attempts = AtomicInteger(0)
        val seenRanges = java.util.concurrent.CopyOnWriteArrayList<String>()
        val srv = IsolatedBridge(
            ticket = "b3".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> error("unused") },
            segmentWithRange = { method, _, idx, rangeHeader ->
                if (idx == 0) {
                    Triple(200, mapOf("Content-Length" to seg0.size.toString()), seg0)
                } else {
                    val attempt = seg1Attempts.incrementAndGet()
                    seenRanges.add("a=$attempt,m=$method,r=$rangeHeader")
                    if (method == "GET" && attempt == 1) {
                        Triple(200, mapOf("Content-Length" to seg1.size.toString()), seg1.copyOf(cutAt))
                    } else {
                        val start = rangeHeader?.let { Regex("bytes=(\\d+)-").matchEntire(it)?.groupValues?.get(1)?.toIntOrNull() }
                        if (start != null && start in 1 until seg1.size) {
                            val tail = seg1.copyOfRange(start, seg1.size)
                            Triple(
                                206,
                                mapOf(
                                    "Content-Length" to tail.size.toString(),
                                    "Content-Range" to "bytes $start-${seg1.size - 1}/${seg1.size}",
                                ),
                                tail,
                            )
                        } else {
                            Triple(200, mapOf("Content-Length" to seg1.size.toString()), seg1)
                        }
                    }
                }
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "n5-range-ok", srv) { _, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Pair<Long, Long>>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) {
                            ended.complete(ctrl.duration to ctrl.currentPosition)
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) {
                        err = error
                        if (!ended.isCompleted) ended.completeExceptionally(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("n5_ok_avd", "demo", "末片Range206续传")), 0)
                }
                try {
                    val (endDur, endPos) = try {
                        withTimeout(12_000L) { ended.await() }
                    } catch (t: Throwable) {
                        val state = withContext(Dispatchers.Main) {
                            "state=${ctrl.playbackState} pwr=${ctrl.playWhenReady} playing=${ctrl.isPlaying} pos=${ctrl.currentPosition} dur=${ctrl.duration} err=${err?.let { classifyPlaybackError(it) }} ranges=$seenRanges"
                        }
                        throw AssertionError("n5_ok_avd failed: $state", t)
                    }
                    assertNull("206 续传恢复不应报错: ${err?.message}", err)
                    assertEquals(2048L, endDur)
                    assertEquals(2048L, endPos)
                    assertEquals(2, srv.countRequests("GET", "/seg/1.m4s"))
                    assertTrue("实机应发出 Range 续传请求: ranges=$seenRanges", seenRanges.any { it.contains("r=bytes=") })
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun serverIgnoringRangeOnMidShortReadFailsWithoutCompleting() = runBlocking {
        // N-5 负例：末片中段短读后服务端忽略 Range 返回 200 OK 全量，实机必须报 Fetch/ShortRead 而绝不判完播。
        val init = synthPcmInit(RATE_HZ)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val seg1 = synthPcmFragment(2, 49_152L, 49_152)
        val cutAt = seg1.size / 2
        val seg1Attempts = AtomicInteger(0)
        val srv = IsolatedBridge(
            ticket = "b4".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> error("unused") },
            segmentWithRange = { method, _, idx, _ ->
                if (idx == 0) {
                    Triple(200, mapOf("Content-Length" to seg0.size.toString()), seg0)
                } else if (method == "GET" && seg1Attempts.incrementAndGet() == 1) {
                    Triple(200, mapOf("Content-Length" to seg1.size.toString()), seg1.copyOf(cutAt))
                } else {
                    Triple(200, mapOf("Content-Length" to seg1.size.toString()), seg1)
                }
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "n5-range-ignore", srv) { _, ctrl, _, coord, _ ->
                var sawEnded = false
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED) sawEnded = true
                    }
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("n5_ign_avd", "demo", "忽略Range实机负例")), 0)
                }
                try {
                    val err = withTimeout(12_000L) { receivedErr.await() }
                    val classified = classifyPlaybackError(err)
                    assertFalse("忽略 Range 绝不能判完播", sawEnded)
                    assertEquals(PlaybackStage.Fetch, classified.stage)
                    assertEquals(PlaybackReason.ShortRead, classified.reason)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun whilePlayingSlowProbeHotQualitySwitchOver250msSucceedsAndCompletes() = runBlocking {
        // N-6：在播态（不先暂停）且候选流 HEAD 探测耗时 360ms（> 250ms）热切音质，实机必须快速收敛无缝切档并完播。
        val init = synthPcmInit(RATE_HZ)
        val partCount = 4
        val segsOrig = List(partCount) { i -> synthTonePcmFragment(i + 1, i.toLong() * PART_FRAMES.toLong(), PART_FRAMES, RATE_HZ, 440.0) }
        val segsCand = List(partCount) { i -> synthTonePcmFragment(i + 1, i.toLong() * PART_FRAMES.toLong(), PART_FRAMES, RATE_HZ, 1320.0) }
        val ticketOrig = "b5".repeat(16)
        val ticketCand = "b6".repeat(16)
        val srv = IsolatedBridge(
            ticket = ticketOrig,
            playlist = { m -> buildPlaylist(m, count = partCount) },
            initBytes = init,
            segment = { _, _ -> error("unused") },
            playlistForPath = { _, m -> buildPlaylist(m, count = partCount) },
            segmentForPath = { method, path, i ->
                if (path.contains(ticketCand)) {
                    if (method == "HEAD") Thread.sleep(360L)
                    200 to (null to segsCand[i])
                } else {
                    200 to (null to segsOrig[i])
                }
            },
            resolvePayload = { baseUrl, req ->
                val quality = req.optString("quality")
                val tk = if (quality == "lossless") ticketCand else ticketOrig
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
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "n6-hot-switch", srv) { _, ctrl, _, coord, _ ->
                val ended = CompletableDeferred<Long>()
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !ended.isCompleted) ended.complete(ctrl.currentPosition)
                    }
                    override fun onPlayerError(error: PlaybackException) {
                        err = error
                        if (!ended.isCompleted) ended.completeExceptionally(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("n6_hot", "demo", "在播慢探测热切")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            !ctrl.isPlaying || ctrl.currentPosition < 300L || coord.availableQualities.none { it.id == "lossless" }
                        }) delay(25)
                    }
                    // 在播态直接切档（不先 pause），候选流每次 HEAD 耗时 360ms。
                    withContext(Dispatchers.Main) { coord.switchQuality("lossless") }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { coord.currentQualityId != "lossless" && err == null }) delay(40)
                    }
                    assertNull("在播热切不应报错: ${err?.message}", err)
                    assertEquals("lossless", coord.currentQualityId)
                    assertFalse("在播慢探测热切不应弹失败提示", coord.toastMessage?.contains("切换失败") == true)

                    val endPos = try {
                        withTimeout(18_000L) { ended.await() }
                    } catch (t: Throwable) {
                        val state = withContext(Dispatchers.Main) {
                            "state=${ctrl.playbackState} pwr=${ctrl.playWhenReady} playing=${ctrl.isPlaying} pos=${ctrl.currentPosition} dur=${ctrl.duration} err=${err?.let { classifyPlaybackError(it) }}"
                        }
                        throw AssertionError("n6_hot failed: $state", t)
                    }
                    assertNull(err)
                    assertEquals(5461L, endPos)
                    assertTrue("切档后应通过真实 AudioTrack 输出候选流 1320Hz", obs.pcmChunks.count { it.dominantHz == 1320.0 } >= 3)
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
    fun rapidTrackSwitchABACancelsInFlightA1AndCompletesA2WithVerifyOnEvents() = runBlocking {
        // N-7：一轮内 A->B->A（首次 A 仍在 isResolvingTrack 中）迟到解析隔离 + 终态 verifyJob 补发 onEvents。
        val init = synthPcmInit(RATE_HZ)
        val segA2 = synthTonePcmFragment(1, 0L, 49_152, RATE_HZ, 1760.0)
        val segOther = synthTonePcmFragment(1, 0L, 49_152, RATE_HZ, 440.0)
        val ticketA1 = "b7".repeat(16)
        val ticketB = "b8".repeat(16)
        val ticketA2 = "b9".repeat(16)
        val resolveACount = AtomicInteger(0)
        val firstAEntered = CountDownLatch(1)
        val releaseFirstA = CountDownLatch(1)
        val srv = IsolatedBridge(
            ticket = ticketA1,
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, _ -> error("unused") },
            segmentForPath = { _, path, _ ->
                200 to (null to if (path.contains(ticketA2)) segA2 else segOther)
            },
            resolvePayload = { baseUrl, req ->
                val id = req.optJSONObject("song")?.optString("id").orEmpty()
                val tk = if (id == "aba_b") {
                    ticketB
                } else if (resolveACount.incrementAndGet() == 1) {
                    firstAEntered.countDown()
                    releaseFirstA.await(5, TimeUnit.SECONDS)
                    ticketA1
                } else {
                    ticketA2
                }
                val path = "/api/proxy/stream/$tk/index.m3u8"
                JSONObject()
                    .put("format", "fmp4-hls")
                    .put("mimeType", "application/x-mpegURL")
                    .put("url", baseUrl + path)
                    .put("proxiedUrl", path)
                    .put("quality", "hq")
                    .put("actualQuality", "hq")
                    .put("qualityLabel", "HQ")
            },
        )
        val obs = RecordingAudioSinkObserver()
        SegmentedAudioSink.observer = obs
        try {
            withIsolatedForegroundPlayback(context, "n7-aba-events", srv) { _, ctrl, _, coord, _ ->
                val endedA2 = CompletableDeferred<Long>()
                var sawEndedOnEvents = false
                var err: PlaybackException? = null
                val spy = object : Player.Listener {
                    override fun onPlaybackStateChanged(playbackState: Int) {
                        if (playbackState == Player.STATE_ENDED && !endedA2.isCompleted) {
                            endedA2.complete(ctrl.currentPosition)
                        }
                    }
                    override fun onEvents(player: Player, events: Player.Events) {
                        if (events.contains(Player.EVENT_PLAYBACK_STATE_CHANGED) && player.playbackState == Player.STATE_ENDED) {
                            sawEndedOnEvents = true
                        }
                    }
                    override fun onPlayerError(error: PlaybackException) { err = error }
                }
                val songA = SongModel("aba_a", "demo", "快切A")
                val songB = SongModel("aba_b", "demo", "快切B")
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(songA), 0)
                }
                try {
                    assertTrue(firstAEntered.await(5, TimeUnit.SECONDS))
                    withContext(Dispatchers.Main) {
                        coord.playSongList(listOf(songB), 0)
                        coord.playSongList(listOf(songA), 0)
                    }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { coord.isResolvingTrack || !ctrl.isPlaying }) delay(25)
                    }
                    releaseFirstA.countDown()
                    val endPos = withTimeout(10_000L) { endedA2.await() }
                    assertNull("A->B->A 后 A#2 应干净完播: ${err?.message}", err)
                    assertEquals(1024L, endPos)
                    assertTrue("终态应收到含 EVENT_PLAYBACK_STATE_CHANGED 的 onEvents", sawEndedOnEvents)
                    assertTrue("A#1 的分段绝不能被拉取", srv.requests.none { it.path.contains(ticketA1) })
                    assertTrue("A#2 应输出 1760Hz", obs.pcmChunks.count { it.dominantHz == 1760.0 } >= 3)
                } finally {
                    releaseFirstA.countDown()
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            SegmentedAudioSink.observer = null
            srv.close()
        }
    }
}
