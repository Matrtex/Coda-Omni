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
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricParser
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine

@Composable
fun rememberPlaybackCoordinator(
    context: Context,
    bridge: BridgeApiClient,
    localStore: AndroidLocalStore? = null,
): PlaybackCoordinator {
    val scope = rememberCoroutineScope()
    val coordinator = remember(bridge) {
        PlaybackCoordinator(bridge, scope, localStore, context.applicationContext.contentResolver::localLyrics)
    }

    DisposableEffect(coordinator.mediaController) {
        val ctrl = coordinator.mediaController
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(state: Int) {
                if (state == Player.STATE_ENDED && !coordinator.isResolvingTrack) {
                    coordinator.playNext(manual = false)
                }
            }
        }
        ctrl?.addListener(listener)
        onDispose { ctrl?.removeListener(listener) }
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

    LaunchedEffect(coordinator.mediaController) {
        while (true) {
            val playing = coordinator.mediaController?.takeUnless { coordinator.isResolvingTrack }?.let { ctrl ->
                coordinator.isPlaying = ctrl.isPlaying
                coordinator.positionMs = ctrl.currentPosition.coerceAtLeast(0L)
                if (ctrl.duration > 0L) coordinator.durationMs = ctrl.duration
                ctrl.isPlaying
            } ?: false
            val index = LyricParser.findActiveIndex(
                coordinator.lyrics, coordinator.positionMs, coordinator.lyricOffsetMs,
            )
            val timed = coordinator.lyrics.getOrNull(index)?.words?.isNotEmpty() == true
            delay(if (!playing) 220L else if (timed) 50L else 150L)
        }
    }

    return coordinator
}
