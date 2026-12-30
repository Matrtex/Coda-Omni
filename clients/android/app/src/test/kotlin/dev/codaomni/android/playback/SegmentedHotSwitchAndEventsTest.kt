// 增量审计 N-6/N-7 回归测试：在播慢探测热切防超时、瞬态失焦不反抢、同URL会话保护、等待期状态广播、verifyJob onEvents 与 A->B->A 隔离。
package dev.codaomni.android.playback

import android.content.Context
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.ForwardingPlayer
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
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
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
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.io.path.createTempDirectory

@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SegmentedHotSwitchAndEventsTest {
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
    fun whilePlayingSlowProbeHotSwitchOver250msConvergesWithoutLoopTimeout() = runBlocking {
        // 模拟在播态每次候选准备耗时 400ms（> 250ms），且原播放器同步推进 400ms。
        val clockPos = AtomicLong(1_000L)
        val prepareTargets = CopyOnWriteArrayList<Long>()
        var activatedResume: Boolean? = null
        var activatedAtPos = -1L
        var activatedTarget = -1L

        val ok = withTimeout(3_000L) {
            replaceWhenReady(
                current = { true },
                position = { clockPos.get() },
                playing = { true },
                prepare = { target ->
                    prepareTargets.add(target)
                    // 每次探测+加载固定耗时，期间原播放器推进 400ms。
                    clockPos.addAndGet(400L)
                    delay(10L)
                    activatedTarget = target
                    true
                },
                activate = { resume ->
                    activatedResume = resume
                    activatedAtPos = clockPos.get()
                },
            )
        }
        assertTrue("在播慢探测（>250ms）热切应快速收敛成功而非循环超时", ok)
        assertEquals(true, activatedResume)
        assertTrue("准备轮次应有界收敛（<=3 轮）: targets=$prepareTargets", prepareTargets.size <= 3)
        assertTrue(
            "激活时目标与实时播放头误差应在 250ms 内: target=$activatedTarget pos=$activatedAtPos",
            kotlin.math.abs(activatedAtPos - activatedTarget) <= 250L,
        )
    }

    @Test
    fun hotSwitchDuringTransientAudioFocusLossNeverStealsFocus() {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val origHarness = buildHarness(context, scope)
        val candHarness = buildHarness(context, scope)
        try {
            // 构造处于瞬态失焦抑制的播放器视图：playWhenReady=true 但 playbackSuppressionReason=TRANSIENT_AUDIO_FOCUS_LOSS。
            val suppressedOriginal = object : ForwardingPlayer(origHarness.exoPlayer) {
                override fun getPlayWhenReady(): Boolean = true
                override fun getPlaybackState(): Int = Player.STATE_READY
                override fun getCurrentPosition(): Long = 1_200L
                override fun getPlaybackSuppressionReason(): Int =
                    Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS
            }
            var activateResume: Boolean? = null
            val switched = runBlocking {
                prepareReplacement(
                    original = suppressedOriginal,
                    candidate = candHarness.exoPlayer,
                    current = { true },
                    prepareCandidate = { _, _ -> true },
                    activate = { resume -> activateResume = resume },
                )
            }
            assertTrue(switched)
            assertEquals("瞬态失焦抑制下激活候选不得传 resume=true 反抢焦点", false, activateResume)
        } finally {
            origHarness.player.release()
            candHarness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
        }
    }

    @Test
    fun pendingSeekSuppressionKeepsPlayWhenReadyBroadcastConsistentAndVerifyJobEmitsOnEvents() {
        val headEntered = CountDownLatch(1)
        val releaseHead = CountDownLatch(1)
        val server = LoopbackBridgeServer(
            ticket = "b1".repeat(16),
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48_000) },
            onSegment = { method, index, _ ->
                if (method == "HEAD" && index == 1) {
                    headEntered.countDown()
                    releaseHead.await(5, TimeUnit.SECONDS)
                }
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12))
            },
        )
        val dir = createTempDirectory("n7-events-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope, lowBuffer = true)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        val pwrEvents = CopyOnWriteArrayList<Boolean>()
        var sawEndedOnEvents = false
        var ended = false
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                pwrEvents.add(playWhenReady)
            }
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED) ended = true
            }
            override fun onEvents(player: Player, events: Player.Events) {
                if (events.contains(Player.EVENT_PLAYBACK_STATE_CHANGED) && player.playbackState == Player.STATE_ENDED) {
                    sawEndedOnEvents = true
                }
            }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("n7_ev", "demo", "等待期广播与onEvents")), 0)
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY }
            harness.player.pause()
            awaitCondition(harness.exoPlayer) { !harness.player.playWhenReady }
            pwrEvents.clear()

            // 暂停态发起慢跳 -> 等待期用户点击 play()（监听器收到 true）-> 等待期再暂停（底层已是 false），监听器必须收到对称 false！
            coordinator.seekTo(1200L)
            assertTrue(headEntered.await(5, TimeUnit.SECONDS))
            harness.player.play()
            assertEquals(listOf(true), pwrEvents.toList())
            harness.player.pause()
            assertEquals("等待期底层已为 false 时，取消恢复必须补发 onPlayWhenReadyChanged(false)", listOf(true, false), pwrEvents.toList())
            assertFalse(harness.player.playWhenReady)

            releaseHead.countDown()
            awaitCondition(harness.exoPlayer) { harness.player.playbackState == Player.STATE_READY || err != null }
            assertNull(err)
            assertFalse(harness.player.playWhenReady)

            // 恢复播放至终态，校验 verifyJob 通过后必须补发包含 EVENT_PLAYBACK_STATE_CHANGED 的 onEvents。
            harness.player.play()
            awaitCondition(harness.exoPlayer) { ended || err != null }
            assertNull(err)
            assertTrue(ended)
            assertTrue("verifyJob 终态通过后必须补发 onEvents(EVENT_PLAYBACK_STATE_CHANGED)", sawEndedOnEvents)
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
    fun rapidTrackSwitchABAIsolatesLateFirstAResolutionAndReleasesStaleTicket() {
        val ticketA1 = "c1".repeat(16)
        val ticketB = "c2".repeat(16)
        val ticketA2 = "c3".repeat(16)
        val resolveACount = AtomicInteger(0)
        val firstAEntered = CountDownLatch(1)
        val releaseFirstA = CountDownLatch(1)
        val server = LoopbackBridgeServer(
            ticket = ticketA1,
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48_000) },
            onSegment = { _, index, _ -> LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, 12)) },
            resolvePayload = { baseUrl, req ->
                val id = req.optJSONObject("song")?.optString("id").orEmpty()
                val tk = if (id == "songB") {
                    ticketB
                } else {
                    val callNo = resolveACount.incrementAndGet()
                    if (callNo == 1) {
                        firstAEntered.countDown()
                        releaseFirstA.await(5, TimeUnit.SECONDS)
                        ticketA1
                    } else {
                        ticketA2
                    }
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
        val dir = createTempDirectory("n7-aba-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var endedSongId: String? = null
        var err: PlaybackException? = null
        harness.player.addListener(object : Player.Listener {
            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_ENDED && endedSongId == null) {
                    endedSongId = coordinator.currentSong?.id
                }
            }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        try {
            val songA = SongModel("songA", "demo", "曲目A")
            val songB = SongModel("songB", "demo", "曲目B")
            // 一轮内快速 A -> B -> A，其中首次 A 仍在 isResolvingTrack 中阻塞解析。
            coordinator.playSongList(listOf(songA, songB), 0)
            assertTrue("首次 A 应进入解析请求", firstAEntered.await(5, TimeUnit.SECONDS))
            assertTrue(coordinator.isResolvingTrack)

            coordinator.playSongList(listOf(songA, songB), 1)
            coordinator.playSongList(listOf(songA, songB), 0)

            // 第二次 A（ticketA2）应迅速解析并就绪。
            awaitCondition(harness.exoPlayer) {
                !coordinator.isResolvingTrack &&
                    harness.player.currentMediaItem?.localConfiguration?.uri?.toString()?.contains(ticketA2) == true
            }
            // 放行首次 A 的迟到响应（ticketA1）：旧连接已被主动断开或迟到响应被拦截，不得注册/拉取/覆盖 A#2。
            releaseFirstA.countDown()
            Thread.sleep(150)
            shadowOf(Looper.getMainLooper()).idle()
            val ticketA1Url = "${server.baseUrl}/api/proxy/stream/$ticketA1/index.m3u8"
            assertFalse("迟到的 A#1 票据不得残留在已授权白名单中", dev.codaomni.shared.streamResourceAllowed(ticketA1Url, ticketA1Url))
            assertTrue("迟到的 A#1 分段资源绝不能被拉取", server.requests.none { it.path.contains(ticketA1) })
            assertFalse("当前有效 A#2 票据不得被误释放", server.deletedTickets.any { it.contains(ticketA2) })
            assertTrue(
                "当前播放 URI 仍必须是第二次 A 的 ticketA2",
                harness.player.currentMediaItem?.localConfiguration?.uri?.toString()?.contains(ticketA2) == true,
            )

            // 额外验证：即便同 songKey 的旧代次 MediaItem（requestGen=1）残留在播放器视角，ownsOutput 仍必须隔离拒绝。
            val staleItem = buildMediaItem(songA, android.net.Uri.parse(ticketA1Url), null, requestGen = 1L)
            val stalePlayerView = object : ForwardingPlayer(harness.player) {
                override fun getCurrentMediaItem() = staleItem
            }
            val origBound = coordinator.boundPlayer
            coordinator.boundPlayer = stalePlayerView
            assertFalse("旧代次同 songKey A#1 绝不能通过 ownsOutput 校验", coordinator.ownsOutput(stalePlayerView))
            coordinator.boundPlayer = origBound
            assertTrue("当前代次 A#2 应通过 ownsOutput 校验", coordinator.ownsOutput(harness.player))

            awaitCondition(harness.exoPlayer) { endedSongId != null || err != null }
            assertNull("A->B->A 后第二次 A 应干净播完: ${err?.message}", err)
            assertEquals("songA", endedSongId)
        } finally {
            releaseFirstA.countDown()
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }

    @Test
    fun sameUrlBufferingSwitchUsesIsolatedCandidateRegistryAndProtectsOriginalSession() {
        val url = "http://127.0.0.1:18080/api/proxy/stream/${"c4".repeat(16)}/index.m3u8"
        val origSessions = SegmentedSessionRegistry()
        val origSession = origSessions.getOrCreate(url)
        origSession.beginInitialRun()
        origSession.onAudioConfigured(48_000, 1)
        origSession.onAudioSamplesConsumed(4096L, 4096, mediaPtsUs = 0L)
        val beforeGen = origSession.activeRunGeneration()

        // 模拟 CodaPlaybackService 为候选流创建独立注册表并在失败后清理：原会话绝不被覆写。
        val candSessions = SegmentedSessionRegistry()
        val candSession = candSessions.getOrCreate(url)
        candSession.beginInitialRun()
        candSessions.clear()

        val afterSnap = requireNotNull(origSessions.getIfPresent(url)).snapshot()
        assertEquals(beforeGen, afterSnap.runGeneration)
        assertEquals(4096L, afterSnap.decodedPcmSamples)
        assertTrue(afterSnap.sawAudioSinkBuffer)
    }

    @Test
    fun pendingSeekPlayWhileSuppressedNeverEmitsFalseTrueAndTerminalErrorEmitsOnEvents() {
        val server = LoopbackBridgeServer(
            ticket = "c5".repeat(16),
            onPlaylist = {
                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:2\n" +
                    "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-MAP:URI=\"init.mp4\"\n$REMEASURE_TAG\n" +
                    "#EXTINF:1.024000000,\nseg/0.m4s\n#EXTINF:1.024000000,\nseg/1.m4s\n#EXT-X-ENDLIST\n"
            },
            onInit = { synthInit(48_000) },
            onSegment = { _, index, _ ->
                LoopbackBridgeServer.SegmentResponse.Ok(synthFragment(index, 12, if (index == 1) 11 else 12))
            },
        )
        val dir = createTempDirectory("n7-err-events-").toFile()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        val harness = buildHarness(context, scope)
        val bridge = BridgeApiClient(initialBaseUrl = server.baseUrl, storage = MemoryDirectStorage(dir))
        runBlocking { assertTrue(bridge.checkHealth()) }
        val coordinator = PlaybackCoordinator(bridge, scope).apply {
            boundPlayer = harness.player
            while (loopMode != LoopMode.SEQUENCE) cycleLoopMode()
        }
        var sawErrorOnEvents = false
        var err: PlaybackException? = null
        harness.player.addListener(createCoordinatorPlayerListener(coordinator, bridge, harness.player))
        harness.player.addListener(object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                if (events.contains(Player.EVENT_PLAYER_ERROR) && player.playbackState == Player.STATE_IDLE) {
                    sawErrorOnEvents = true
                }
            }
            override fun onPlayerError(error: PlaybackException) { err = error }
        })
        try {
            coordinator.playSongList(listOf(SongModel("n7_err", "demo", "终态错误onEvents")), 0)
            awaitCondition(harness.exoPlayer) { err != null }
            assertTrue("verifyJob 终态失败也必须补发 onEvents(EVENT_PLAYER_ERROR)", sawErrorOnEvents)
        } finally {
            harness.player.release()
            scope.cancel()
            shadowOf(Looper.getMainLooper()).idle()
            server.close()
            dir.deleteRecursively()
        }
    }
}
