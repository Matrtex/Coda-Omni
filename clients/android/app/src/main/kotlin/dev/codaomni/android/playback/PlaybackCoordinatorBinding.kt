// Android 原生播放协调器 Compose 生命周期绑定：自动连接与断线重连 MediaController、同步实时播放进度与厂商切歌桥接。

package dev.codaomni.android.playback

import android.content.ComponentName
import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.core.content.ContextCompat
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricParser
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

internal fun createCoordinatorPlayerListener(
    coordinator: PlaybackCoordinator,
    bridge: BridgeApiClient,
    ctrl: Player,
): Player.Listener = object : Player.Listener {
    private var started = System.nanoTime()

    override fun onIsPlayingChanged(isPlaying: Boolean) {
        coordinator.isPlaying = isPlaying
        if (isPlaying) LocalDiagnostics.record(DiagnosticEvent.PLAYING, bridge.remoteBridgeOnline, started)
    }

    override fun onPlaybackStateChanged(state: Int) {
        if (!coordinator.ownsOutput(ctrl)) return
        if (state == Player.STATE_BUFFERING) started = System.nanoTime()
        if (ctrl.duration > 0L) coordinator.durationMs = ctrl.duration
        when (state) {
            Player.STATE_READY -> coordinator.onOutputReady()
            Player.STATE_ENDED -> {
                coordinator.positionMs = ctrl.currentPosition.coerceAtLeast(0L)
                coordinator.playNext(manual = false)
            }
        }
    }

    override fun onPlayerError(error: PlaybackException) {
        if (!coordinator.ownsOutput(ctrl)) return
        val classified = classifyPlaybackError(error)
        LocalDiagnostics.record(
            event = classified.event,
            bridge = bridge.remoteBridgeOnline,
            started = started,
            stage = classified.stage,
            reason = classified.reason,
            deltaFrames = classified.deltaFrames,
        )
        coordinator.failPlayback(classified.userMessage)
    }
}

@Composable
fun rememberPlaybackCoordinator(
    context: Context,
    bridge: BridgeApiClient,
    localStore: AndroidLocalStore? = null,
    foreground: Boolean = true,
    eco: Boolean = false,
    expanded: Boolean = false,
): PlaybackCoordinator {
    val scope = rememberCoroutineScope()
    val coordinator = remember(bridge) {
        PlaybackCoordinator(bridge, scope, localStore, context.applicationContext.contentResolver::localLyrics)
    }

    LaunchedEffect(coordinator) {
        bridge.playbackGeneration.collect(coordinator::onContextChanged)
    }

    LaunchedEffect(coordinator.currentSong, coordinator.isPlaying, coordinator.allQueueTracks, coordinator.loopMode) {
        if (coordinator.isPlaying) coordinator.prefetchNext()
    }

    DisposableEffect(coordinator.mediaController) {
        val ctrl = coordinator.mediaController
        val listener = ctrl?.let { createCoordinatorPlayerListener(coordinator, bridge, it) }
        if (ctrl != null && listener != null) {
            ctrl.addListener(listener)
            ctrl.playerError?.let(listener::onPlayerError)
            if (ctrl.playbackState == Player.STATE_READY) listener.onPlaybackStateChanged(Player.STATE_READY)
        }
        onDispose { if (ctrl != null && listener != null) ctrl.removeListener(listener) }
    }

    DisposableEffect(coordinator) {
        OemPlaybackBridge.onSkipNext = { coordinator.playNext(manual = true) }
        OemPlaybackBridge.onSkipPrevious = { coordinator.playPrevious() }
        onDispose {
            OemPlaybackBridge.onSkipNext = null
            OemPlaybackBridge.onSkipPrevious = null
        }
    }

    DisposableEffect(context) {
        var activeFuture: ListenableFuture<MediaController>? = null
        fun connectAsync(): ListenableFuture<MediaController> {
            val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
            val future = MediaController.Builder(context, token).buildAsync()
            activeFuture = future
            future.addListener(
                {
                    coordinator.mediaController = runCatching { future.get() }.getOrNull()
                },
                ContextCompat.getMainExecutor(context),
            )
            return future
        }
        connectAsync()
        coordinator.controllerProvider = {
            val existing = coordinator.mediaController
            if (existing != null && existing.isConnected) {
                existing
            } else {
                val future = activeFuture?.takeIf { !it.isDone } ?: connectAsync()
                suspendCancellableCoroutine<MediaController?> { cont ->
                    future.addListener(
                        {
                            val ctrl = runCatching { future.get() }.getOrNull()
                            if (cont.isActive) cont.resumeWith(Result.success(ctrl))
                        },
                        ContextCompat.getMainExecutor(context),
                    )
                }
            }
        }
        onDispose {
            coordinator.controllerProvider = null
            coordinator.mediaController = null
            activeFuture?.let { MediaController.releaseFuture(it) }
        }
    }

    LaunchedEffect(coordinator.mediaController, foreground, eco, expanded, coordinator.isResolvingTrack, coordinator.isPlaying) {
        if (!foreground) return@LaunchedEffect
        while (true) {
            val playing = coordinator.mediaController?.takeIf { coordinator.ownsOutput(it) }?.let { ctrl ->
                coordinator.isPlaying = ctrl.isPlaying
                coordinator.positionMs = ctrl.currentPosition.coerceAtLeast(0L)
                if (ctrl.duration > 0L) coordinator.durationMs = ctrl.duration
                ctrl.isPlaying
            } ?: false
            val index = LyricParser.findActiveIndex(
                coordinator.lyrics, coordinator.positionMs, coordinator.lyricOffsetMs,
            )
            val timed = coordinator.lyrics.getOrNull(index)?.words?.isNotEmpty() == true
            delay(when {
                !playing || !expanded -> 1000L
                eco -> 250L
                timed -> 50L
                else -> 150L
            })
        }
    }

    return coordinator
}
