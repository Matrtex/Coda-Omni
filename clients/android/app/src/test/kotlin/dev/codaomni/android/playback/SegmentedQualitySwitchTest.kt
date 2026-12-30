// 分段播放切档候选、取消传播与过期定位防覆写回归测试。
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
import dev.codaomni.shared.REMEASURE_TAG
import dev.codaomni.shared.SeekPoint
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedQualitySwitchTest {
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
    fun qualitySwitchToSegmentedCandidateResolvesSeekAndVerifiesTerminal() {
        val ticketOrig = "1".repeat(32)
        val ticketCand = "2".repeat(32)
        val server = LoopbackBridgeServer(
            ticket = ticketOrig,
            onPlaylist = { measured ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 3) {
                        val dur = if (i in measured) 65536.0 / 48000.0 else 1.370
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 16, 16)) },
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
        val dir = createTempDirectory("app-cand-seg-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val sharedSessions = SegmentedSessionRegistry()
        val origHarness = buildHarness(context, scope, sessions = sharedSessions, lowBuffer = true)
        val candHarness = buildHarness(context, scope, sessions = sharedSessions, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = origHarness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var activeEnded = false
        var activeError: PlaybackException? = null
        origHarness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, origHarness.player))
        var activated = false
        OemPlaybackBridge.switchStream = { item, _, current ->
            val url = requireNotNull(item.localConfiguration?.uri?.toString())
            candHarness.activeManifest.url = url
            val candSession = sharedSessions.getOrCreate(url).also { it.beginInitialRun() }
            prepareReplacement(
                original = origHarness.player,
                candidate = candHarness.exoPlayer,
                current = current,
                prepareCandidate = { position, _ ->
                    prepareSegmentedCandidate(
                        candidate = candHarness.exoPlayer,
                        item = item,
                        positionMs = position,
                        session = candSession,
                        createMediaSource = { candHarness.sourceFactory.createMediaSource(it) },
                    )
                },
                activate = { resume ->
                    activated = true
                    origHarness.player.cancelPendingOperations()
                    candHarness.player.adoptCommittedSession(url, candSession)
                    coordinator.boundPlayer = candHarness.player
                    candHarness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, candHarness.player))
                    candHarness.player.addListener(object : Player.Listener {
                        override fun onPlaybackStateChanged(playbackState: Int) { if (playbackState == Player.STATE_ENDED) activeEnded = true }
                        override fun onPlayerError(error: PlaybackException) { activeError = error }
                    })
                    candHarness.exoPlayer.playWhenReady = resume
                },
            )
        }
        try {
            coordinator.playSongList(listOf(SongModel("cand", "demo", "切档候选")), 0)
            awaitCondition(origHarness.exoPlayer) {
                origHarness.player.playbackState == Player.STATE_READY && coordinator.availableQualities.any { it.id == "lossless" }
            }
            origHarness.player.pause()
            coordinator.seekTo(2732L)
            awaitCondition(origHarness.exoPlayer) { origHarness.player.playbackState == Player.STATE_READY }
            assertEquals(2732L, origHarness.player.currentPosition)

            // 重置宿主测量态，让无损候选流在 2732ms 经历冷定位重选（part 1 -> part 2）。
            server.measured.clear()
            server.measured.add(0)
            coordinator.switchQuality("lossless")
            awaitCondition(listOf(origHarness.exoPlayer, candHarness.exoPlayer)) {
                activated && coordinator.currentQualityId == "lossless"
            }
            val candManifest = "${server.baseUrl}/api/proxy/stream/$ticketCand/index.m3u8"
            assertEquals(SeekPoint(2, 64), sharedSessions.getIfPresent(candManifest)?.lastSeekPoint())
            assertEquals(4096L, candHarness.player.duration)

            // 切档后继续播完至终态，验证后缀帧数校对通过无 FrameMismatch。
            candHarness.player.play()
            awaitCondition(listOf(origHarness.exoPlayer, candHarness.exoPlayer)) { activeEnded || activeError != null }
            assertNull("切档候选播至终态不应失败", activeError)
            assertTrue(activeEnded)
            assertEquals(4096L, candHarness.player.currentPosition)
        } finally {
            origHarness.player.release()
            candHarness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun qualitySwitchCancellationPropagatesAndOldTaskNeverTouchesNewTrackCacheOrToast() {
        val ticketA = "a".repeat(32)
        val ticketB = "f".repeat(32)
        val resolveCount = AtomicInteger(0)
        val server = LoopbackBridgeServer(
            ticket = ticketA,
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n" +
                    "#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
            resolvePayload = { baseUrl, req ->
                val id = req.optJSONObject("song")?.optString("id").orEmpty()
                val quality = req.optString("quality")
                val chosenTicket = when {
                    quality == "lossless" -> "%032x".format(resolveCount.get() + 0x1000L)
                    id == "songB" -> ticketB
                    else -> ticketA
                }
                val path = "/api/proxy/stream/$chosenTicket/index.m3u8"
                resolveCount.incrementAndGet()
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
        val dir = createTempDirectory("app-switch-cancel-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply { boundPlayer = harness.player }
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        try {
            val songA = SongModel("songA", "demo", "曲目A")
            val songB = SongModel("songB", "demo", "曲目B")
            coordinator.playSongList(listOf(songA, songB), 0)
            awaitCondition(harness.exoPlayer) { !coordinator.isResolvingTrack && coordinator.availableQualities.any { it.id == "lossless" } }

            val enteredSwitch = CompletableDeferred<Unit>()
            var switchCancelled = false
            OemPlaybackBridge.switchStream = { _, _, _ ->
                enteredSwitch.complete(Unit)
                try { awaitCancellation() } catch (e: CancellationException) { switchCancelled = true; throw e }
            }
            coordinator.switchQuality("lossless")
            awaitCondition(harness.exoPlayer) { enteredSwitch.isCompleted }

            coordinator.playSongList(listOf(songA, songB), 1)
            awaitCondition(harness.exoPlayer) { !coordinator.isResolvingTrack && coordinator.currentSong?.id == "songB" }
            assertTrue(switchCancelled)
            assertFalse(coordinator.toastMessage?.contains("切换失败") == true)
            awaitCondition(harness.exoPlayer) { server.deletedTickets.any { it.contains("%032x".format(0x1001L)) } }
            assertFalse(server.deletedTickets.any { it.contains(ticketB) })
            assertEquals("songB", coordinator.currentSong?.id)
            assertEquals("songB", harness.player.currentMediaItem?.mediaId?.substringAfter(':'))

            val raceEntered = CompletableDeferred<Unit>()
            val releaseRace = CompletableDeferred<Unit>()
            OemPlaybackBridge.switchStream = { _, _, _ -> raceEntered.complete(Unit); releaseRace.await(); false }
            coordinator.switchQuality("lossless")
            awaitCondition(harness.exoPlayer) { raceEntered.isCompleted }
            coordinator.playSongList(listOf(songA, songB), 0)
            releaseRace.complete(Unit)
            awaitCondition(harness.exoPlayer) { !coordinator.isResolvingTrack && coordinator.currentSong?.id == "songA" }
            assertFalse(coordinator.toastMessage?.contains("切换失败") == true)

            OemPlaybackBridge.switchStream = { _, _, _ -> false }
            coordinator.switchQuality("lossless")
            awaitCondition(harness.exoPlayer) { coordinator.toastMessage == "切换失败，保持原音质" }
            assertEquals("songA", coordinator.currentSong?.id)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun supersededSeekReportsBufferingUntilCommitAndNeverOverwritesNewerTarget() {
        val slowHeadGate = CountDownLatch(1)
        val head1Entered = CountDownLatch(1)
        val server = LoopbackBridgeServer(
            ticket = "9".repeat(32),
            onPlaylist = { measured ->
                buildString {
                    append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
                    append("#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n")
                    for (i in 0 until 3) {
                        val dur = if (i in measured) 65536.0 / 48000.0 else 1.370
                        append(String.format(Locale.US, "#EXTINF:%.9f,\nseg/%d.m4s\n", dur, i))
                    }
                    append("#EXT-X-ENDLIST\n")
                }
            },
            onInit = { synthInit(48000) },
            onSegment = { method, index, _ ->
                if (method == "HEAD" && index == 1) {
                    head1Entered.countDown()
                    slowHeadGate.await(5, TimeUnit.SECONDS)
                }
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 16, 16))
            },
        )
        val dir = createTempDirectory("app-stale-seek-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        val coordinator = PlaybackCoordinator(bridge, scope).apply { boundPlayer = harness.player }
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        try {
            runBlocking { assertTrue(bridge.checkHealth()) }
            coordinator.playSongList(listOf(SongModel("stale_seek", "demo", "过期定位")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            harness.player.pause()

            coordinator.seekTo(1500L)
            assertEquals("异步定位解析中不得误报 STATE_READY", Player.STATE_BUFFERING, harness.player.playbackState)
            assertTrue(head1Entered.await(5, TimeUnit.SECONDS))

            coordinator.seekTo(3000L)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            slowHeadGate.countDown()
            Thread.sleep(100)
            shadowOf(Looper.getMainLooper()).idle()
            shadowOf(harness.exoPlayer.playbackLooper).idle()
            val finalPoint = requireNotNull(harness.sessions.getIfPresent(server.manifestUrl)?.lastSeekPoint())
            assertEquals(2, finalPoint.index)
            assertEquals(3000L, coordinator.positionMs)
        } finally {
            slowHeadGate.countDown()
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }
}
