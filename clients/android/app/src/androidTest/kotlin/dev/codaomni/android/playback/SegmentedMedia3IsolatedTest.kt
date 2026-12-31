// 真实 Media3 + CodaPlaybackService 前台获焦核心五场景与 2732/60076 双重选独立隔离测试。
package dev.codaomni.android.playback

import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.IsolatedBridge
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmFragment
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.synthPcmInit
import dev.codaomni.android.playback.SegmentedMedia3TestSupport.withIsolatedForegroundPlayback
import dev.codaomni.shared.LocalDiagnostics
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
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class SegmentedMedia3IsolatedTest {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun lastMsSeek2047NotClampedAndCompletesAt2048() = runBlocking {
        val init = synthPcmInit(48_000)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val seg1 = synthPcmFragment(2, 49_152L, 49_152)
        val srv = IsolatedBridge(
            ticket = "11".repeat(16),
            playlist = { m ->
                val d1 = if (1 in m) 49_152.0 / 48_000.0 else 1.020
                String.format(
                    Locale.US,
                    "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                        "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                        "#EXTINF:%.9f,\nseg/0.m4s\n#EXTINF:%.9f,\nseg/1.m4s\n#EXT-X-ENDLIST\n",
                    49_152.0 / 48_000.0,
                    d1,
                )
            },
            initBytes = init,
            segment = { _, i -> 200 to (null to if (i == 0) seg0 else seg1) },
        )
        try {
            withIsolatedForegroundPlayback(context, "last-ms", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("last_ms", "demo", "2047完播", durationMs = 2044L)), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.durationMs = 2044L
                        coord.seekTo(2047L)
                        assertEquals("2047 不得被过期 2044 夹逼", 2047L, coord.positionMs)
                    }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            ctrl.duration < 2048L || ctrl.playbackState == Player.STATE_BUFFERING
                        }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        assertEquals(2048L, ctrl.duration)
                        ctrl.play()
                    }
                    val (endDur, endPos) = withTimeout(10_000L) { ended.await() }
                    assertNull("完播不应报错: ${err?.message}", err)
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
    fun reselect2732ColdSeekProbesSeg1ThenSelectsSeg2WithoutGetSeg1() = runBlocking {
        val init = synthPcmInit(48_000)
        val segs = Array(3) { i -> synthPcmFragment(i + 1, i.toLong() * 65_536L, 65_536) }
        val seg0Started = CountDownLatch(1)
        val releaseSeg0 = CountDownLatch(1)
        val srv = IsolatedBridge(
            ticket = "21".repeat(16),
            playlist = { m ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n")
                    append("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0..2) {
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
            withIsolatedForegroundPlayback(context, "reselect-2732", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("reselect_2732", "demo", "2732冷跳重选", durationMs = 4105L)), 0)
                }
                try {
                    assertTrue("应开始拉取首片", seg0Started.await(5, TimeUnit.SECONDS))
                    withContext(Dispatchers.Main) {
                        coord.seekTo(2732L)
                        assertEquals(2732L, coord.positionMs)
                    }
                    releaseSeg0.countDown()
                    val (endDur, endPos) = withTimeout(10_000L) { ended.await() }
                    assertNull("2732 重选不应报错: ${err?.message}", err)
                    assertEquals("2732 冷跳重选不得下载第 1 片正文", 0, srv.countRequests("GET", "/seg/1.m4s"))
                    assertEquals(1, srv.countRequests("HEAD", "/seg/1.m4s"))
                    assertEquals(1, srv.countRequests("HEAD", "/seg/2.m4s"))
                    assertTrue(srv.countRequests("GET", "/seg/2.m4s") >= 1)
                    assertEquals(4096L, endDur)
                    assertEquals(4096L, endPos)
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
    fun reselect60076BeyondPrebufferWindowProbesSeg43ThenSelectsSeg44() = runBlocking {
        val init = synthPcmInit(48_000)
        val partCount = 45
        val partSec = 65_536.0 / 48_000.0
        val srv = IsolatedBridge(
            ticket = "22".repeat(16),
            playlist = { m ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n")
                    append("#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until partCount) {
                        val d = if (i < 43 || i in m) partSec else 1.370
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", d, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            initBytes = init,
            segment = { _, i -> 200 to (null to synthPcmFragment(i + 1, i.toLong() * 65_536L, 65_536)) },
        )
        try {
            withIsolatedForegroundPlayback(context, "reselect-60076", srv) { _, ctrl, _, coord, _ ->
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
                    coord.playSongList(listOf(SongModel("reselect_60076", "demo", "60076冷跳重选", durationMs = 61_449L)), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.seekTo(60_076L)
                    }
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) {
                            ctrl.duration != 61_440L || ctrl.playbackState != Player.STATE_READY
                        }) delay(25)
                    }
                    assertEquals(0, srv.countRequests("GET", "/seg/43.m4s"))
                    assertEquals(1, srv.countRequests("HEAD", "/seg/43.m4s"))
                    assertEquals(1, srv.countRequests("HEAD", "/seg/44.m4s"))
                    withContext(Dispatchers.Main) { ctrl.play() }
                    val (endDur, endPos) = withTimeout(10_000L) { ended.await() }
                    assertNull(err)
                    assertEquals(61_440L, endDur)
                    assertEquals(61_440L, endPos)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun deterministic502ClockFailsFastWithoutRetryAndSanitizesDiagnostics() = runBlocking {
        val ticket = "33".repeat(16)
        val init = synthPcmInit(48_000)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val srv = IsolatedBridge(
            ticket = ticket,
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.020000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, i -> if (i == 0) 200 to (null to seg0) else 502 to ("clock" to null) },
        )
        try {
            withIsolatedForegroundPlayback(context, "502-clock", srv) { _, ctrl, _, coord, _ ->
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("clock502", "demo", "502测试")), 0)
                }
                try {
                    val err = withTimeout(10_000L) { receivedErr.await() }
                    val classified = classifyPlaybackError(err)
                    assertEquals(PlaybackStage.Duration, classified.stage)
                    assertEquals(PlaybackReason.ClockRejected, classified.reason)
                    assertEquals("确定性 502 clock 不得盲重试", 1, srv.countRequests("GET", "/seg/1.m4s"))
                    val diag = LocalDiagnostics.export()
                    assertTrue(diag.contains("stage=Duration reason=ClockRejected"))
                    assertFalse(diag.contains(ticket))
                    assertFalse(diag.contains("127.0.0.1"))
                    assertFalse(diag.contains("/api/proxy/stream/"))
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun shortReadRetriesWithinBoundAndClassifiesFetchShortRead() = runBlocking {
        val init = synthPcmInit(48_000)
        val seg0 = synthPcmFragment(1, 0L, 49_152)
        val seg1Full = synthPcmFragment(2, 49_152L, 49_152)
        val srv = IsolatedBridge(
            ticket = "44".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, i ->
                if (i == 0) 200 to (null to seg0)
                else 200 to (seg1Full.size.toString() to seg1Full.copyOf(seg1Full.size - 1))
            },
        )
        try {
            withIsolatedForegroundPlayback(context, "short-read", srv) { _, ctrl, _, coord, _ ->
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("shortread", "demo", "短读测试")), 0)
                }
                try {
                    val err = withTimeout(10_000L) { receivedErr.await() }
                    val classified = classifyPlaybackError(err)
                    assertEquals(PlaybackStage.Fetch, classified.stage)
                    assertEquals(PlaybackReason.ShortRead, classified.reason)
                    assertEquals(
                        1 + SegmentLoadErrorPolicy.MAX_TRANSIENT_RETRIES,
                        srv.countRequests("GET", "/seg/1.m4s"),
                    )
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }

    @Test
    fun legacyNoMarkerSkipsRefreshAndProbeAndPreservesEarlyEndGuard() = runBlocking {
        val init = synthPcmInit(48_000)
        // 无 #CODA-REMEASURE:1，清单估时 4000ms，实际各片仅 12000 帧（250ms），共 500ms 触发 1500ms 提前结束防线。
        val seg0 = synthPcmFragment(1, 0L, 12_000)
        val seg1 = synthPcmFragment(2, 12_000L, 12_000)
        val srv = IsolatedBridge(
            ticket = "55".repeat(16),
            playlist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n" +
                    "#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:2.000000000,\nseg/0.m4s\n#EXTINF:2.000000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            initBytes = init,
            segment = { _, i -> 200 to (null to if (i == 0) seg0 else seg1) },
        )
        try {
            withIsolatedForegroundPlayback(context, "legacy-nomarker", srv) { _, ctrl, _, coord, _ ->
                val receivedErr = CompletableDeferred<PlaybackException>()
                val spy = object : Player.Listener {
                    override fun onPlayerError(error: PlaybackException) {
                        if (!receivedErr.isCompleted) receivedErr.complete(error)
                    }
                }
                withContext(Dispatchers.Main) {
                    ctrl.addListener(spy)
                    coord.playSongList(listOf(SongModel("legacy", "demo", "旧端无标志")), 0)
                }
                try {
                    withTimeout(10_000L) {
                        while (withContext(Dispatchers.Main) { ctrl.playbackState != Player.STATE_READY }) delay(25)
                    }
                    val manifestCountBefore = srv.countRequests("GET", "/index.m3u8")
                    withContext(Dispatchers.Main) {
                        ctrl.pause()
                        coord.seekTo(100L)
                    }
                    delay(300)
                    assertEquals(manifestCountBefore, srv.countRequests("GET", "/index.m3u8"))
                    assertEquals(0, srv.requests.count { it.method == "HEAD" })

                    withContext(Dispatchers.Main) { ctrl.play() }
                    val err = withTimeout(10_000L) { receivedErr.await() }
                    val classified = classifyPlaybackError(err)
                    assertEquals(PlaybackStage.Duration, classified.stage)
                    assertEquals(PlaybackReason.EarlyEnd, classified.reason)
                } finally {
                    withContext(Dispatchers.Main) { ctrl.removeListener(spy) }
                }
            }
        } finally {
            srv.close()
        }
    }
}
