// 音质切换采用独立候选播放器，只有就绪且与当前播放位置对齐后才移交会话。
package dev.codaomni.android.playback

import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

internal suspend fun replaceWhenReady(
    current: () -> Boolean,
    position: () -> Long,
    playing: () -> Boolean,
    prepare: suspend (Long) -> Boolean,
    activate: (Boolean) -> Unit,
): Boolean {
    while (current()) {
        val target = position()
        if (!prepare(target)) return false
        currentCoroutineContext().ensureActive()
        if (!current()) return false
        val resume = playing()
        // 正在播放允许短暂调度误差；暂停时必须精确落在用户刚刚拖到的位置。
        if (abs(position() - target) > (if (resume) 250L else 0L)) continue
        activate(resume)
        return true
    }
    return false
}

private suspend fun ExoPlayer.awaitReady(): Boolean {
    val result = CompletableDeferred<Boolean>()
    val listener = object : Player.Listener {
        override fun onPlayerError(error: PlaybackException) { result.complete(false) }

        override fun onPlaybackStateChanged(playbackState: Int) {
            when (playbackState) {
                Player.STATE_READY -> result.complete(currentTracks.isTypeSelected(androidx.media3.common.C.TRACK_TYPE_AUDIO))
                Player.STATE_ENDED -> result.complete(false)
            }
        }
    }
    addListener(listener)
    return try {
        listener.onPlaybackStateChanged(playbackState)
        result.await()
    } finally {
        removeListener(listener)
    }
}

internal suspend fun prepareReplacement(
    original: ExoPlayer,
    candidate: ExoPlayer,
    current: () -> Boolean,
    prepareSource: (Long) -> Unit,
    activate: (Boolean) -> Unit,
): Boolean {
    var committed = false
    var first = true
    try {
        withTimeoutOrNull(15_000L) {
            replaceWhenReady(
                current = { current() && original.playbackState != Player.STATE_ENDED },
                position = { original.currentPosition.coerceAtLeast(0) },
                playing = { original.playWhenReady },
                prepare = { position ->
                    if (first) {
                        first = false
                        prepareSource(position)
                        candidate.prepare()
                    } else candidate.seekTo(position)
                    candidate.awaitReady()
                },
                activate = { resume ->
                    activate(resume)
                    committed = true
                },
            )
        }
        return committed
    } finally {
        if (!committed) candidate.release()
    }
}
