// 音质切换采用独立候选播放器，只有就绪且与当前播放位置对齐后才移交会话。
package dev.codaomni.android.playback

import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

private const val MAX_PLAYING_DRIFT_MS = 250L
private const val MAX_LEAD_MS = 2_000L
private const val LEAD_PADDING_MS = 50L

internal suspend fun replaceWhenReady(
    current: () -> Boolean,
    position: () -> Long,
    playing: () -> Boolean,
    prepare: suspend (Long) -> Boolean,
    activate: (Boolean) -> Unit,
): Boolean = replaceWhenReady(
    current = current,
    position = position,
    playing = playing,
    duration = { -1L },
    awaitStepMs = 20L,
    prepare = prepare,
    activate = activate,
)

internal suspend fun replaceWhenReady(
    current: () -> Boolean,
    position: () -> Long,
    playing: () -> Boolean,
    duration: () -> Long,
    awaitStepMs: Long = 20L,
    prepare: suspend (Long) -> Boolean,
    activate: (Boolean) -> Unit,
): Boolean {
    var leadMs = 0L
    while (current()) {
        val startPos = position()
        val playingBefore = playing()
        val target = if (playingBefore && leadMs > 0L) {
            val raw = startPos + leadMs
            val dur = duration()
            if (dur > MAX_PLAYING_DRIFT_MS) raw.coerceAtMost(dur - 1L) else raw
        } else {
            startPos
        }
        if (!prepare(target)) return false
        currentCoroutineContext().ensureActive()
        if (!current()) return false

        var resume = playing()
        var nowPos = position()
        // 预测提前量使候选略超前于在播原流时，短等待原流平滑追上即可零重备无缝切入。
        if (resume && target - nowPos > MAX_PLAYING_DRIFT_MS) {
            val waitBudgetMs = (target - nowPos + MAX_PLAYING_DRIFT_MS).coerceAtMost(MAX_LEAD_MS + 500L)
            var waitedMs = 0L
            while (current() && playing() && target - nowPos > MAX_PLAYING_DRIFT_MS && waitedMs < waitBudgetMs) {
                delay(awaitStepMs)
                waitedMs += awaitStepMs
                val nextPos = position()
                if (nextPos < nowPos || nextPos > target + MAX_PLAYING_DRIFT_MS) break
                nowPos = nextPos
            }
            if (!current()) return false
            resume = playing()
            nowPos = position()
        }

        // 正在播放允许短暂调度误差；暂停或失焦抑制时必须精确落在当前位置。
        if (abs(nowPos - target) <= (if (resume) MAX_PLAYING_DRIFT_MS else 0L)) {
            activate(resume)
            return true
        }
        leadMs = if (resume && nowPos > startPos) {
            minOf(maxOf(leadMs, nowPos - startPos) + LEAD_PADDING_MS, MAX_LEAD_MS)
        } else {
            0L
        }
    }
    return false
}

internal suspend fun ExoPlayer.awaitReady(): Boolean {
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
    original: Player,
    candidate: ExoPlayer,
    current: () -> Boolean,
    prepareCandidate: suspend (position: Long, first: Boolean) -> Boolean,
    activate: (Boolean) -> Unit,
): Boolean {
    var committed = false
    var first = true
    try {
        withTimeoutOrNull(15_000L) {
            replaceWhenReady(
                current = { current() && original.playbackState != Player.STATE_ENDED },
                position = { original.currentPosition.coerceAtLeast(0) },
                playing = {
                    original.playWhenReady &&
                        original.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE
                },
                prepare = { position ->
                    val isFirst = first
                    first = false
                    prepareCandidate(position, isFirst)
                },
                activate = { resume ->
                    activate(resume)
                    committed = true
                },
                duration = { original.duration },
            )
        }
        return committed
    } finally {
        if (!committed) candidate.release()
    }
}
