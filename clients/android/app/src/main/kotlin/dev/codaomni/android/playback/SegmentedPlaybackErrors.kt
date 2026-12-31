// Android 分段播放统一错误映射与 IPC 脱敏封装，确保票据与回环地址不进入异常链或日志。
package dev.codaomni.android.playback

import android.os.Bundle
import androidx.annotation.OptIn
import androidx.media3.common.PlaybackException
import androidx.media3.common.util.UnstableApi
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.StreamResourceException
import dev.codaomni.shared.TimelineIssue

private const val EXTRA_STAGE = "coda.stage"
private const val EXTRA_REASON = "coda.reason"
private const val EXTRA_DELTA_FRAMES = "coda.deltaFrames"

internal data class ClassifiedPlaybackError(
    val event: DiagnosticEvent,
    val stage: PlaybackStage,
    val reason: PlaybackReason,
    val userMessage: String,
    val deltaFrames: Long? = null,
)

private fun containsSensitiveRoute(text: String?): Boolean {
    if (text.isNullOrEmpty()) return false
    return text.contains("127.0.0.1") || text.contains("/api/proxy/stream/")
}

internal fun TimelineIssue.toStreamResourceException(): StreamResourceException {
    val (stage, reason, delta) = toStageReason()
    val message = when (this) {
        TimelineIssue.InvalidManifest -> "分段清单已失效"
        TimelineIssue.Incomplete -> "分段播放未完整结束"
        is TimelineIssue.FrameMismatch -> "分段解码帧数与清单不一致"
        TimelineIssue.ReadFailed -> "分段读取失败"
        TimelineIssue.Empty -> "音频流未产出有效采样"
        TimelineIssue.EarlyEnd -> "音频流提前结束"
    }
    return StreamResourceException(stage, reason, message, retryable = false, deltaFrames = delta)
}

internal fun findStreamResourceException(throwable: Throwable?): StreamResourceException? {
    var cursor = throwable
    repeat(16) {
        if (cursor == null) return null
        if (cursor is StreamResourceException) return cursor
        cursor = cursor.cause
    }
    return null
}

@OptIn(UnstableApi::class)
internal fun toPlaybackException(ex: StreamResourceException): PlaybackException {
    val code = when (ex.stage) {
        PlaybackStage.Init, PlaybackStage.Fetch -> PlaybackException.ERROR_CODE_IO_UNSPECIFIED
        PlaybackStage.Duration -> PlaybackException.ERROR_CODE_PARSING_MANIFEST_MALFORMED
        PlaybackStage.Decode -> PlaybackException.ERROR_CODE_DECODING_FAILED
        PlaybackStage.Output -> PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED
    }
    val extras = Bundle().apply {
        putString(EXTRA_STAGE, ex.stage.name)
        putString(EXTRA_REASON, ex.reason.name)
        ex.deltaFrames?.let { putLong(EXTRA_DELTA_FRAMES, it) }
    }
    return PlaybackException(ex.message ?: "分段播放失败", ex, code, extras)
}

@OptIn(UnstableApi::class)
internal fun enrichPlaybackException(
    error: PlaybackException,
    fallback: StreamResourceException? = null,
    segmented: Boolean = false,
): PlaybackException {
    val hasExtras = error.extras.containsKey(EXTRA_STAGE) && error.extras.containsKey(EXTRA_REASON)
    if (hasExtras && (!segmented || !containsSensitiveRoute(error.message))) return error
    val resource = findStreamResourceException(error) ?: fallback
    if (resource != null) {
        val extras = Bundle(error.extras).apply {
            putString(EXTRA_STAGE, resource.stage.name)
            putString(EXTRA_REASON, resource.reason.name)
            resource.deltaFrames?.let { putLong(EXTRA_DELTA_FRAMES, it) }
        }
        return PlaybackException(resource.message ?: "分段播放失败", resource, error.errorCode, extras)
    }
    if (segmented) {
        val classified = classifyPlaybackError(error)
        val extras = Bundle().apply {
            putString(EXTRA_STAGE, classified.stage.name)
            putString(EXTRA_REASON, classified.reason.name)
            classified.deltaFrames?.let { putLong(EXTRA_DELTA_FRAMES, it) }
        }
        return PlaybackException(classified.userMessage, null, error.errorCode, extras)
    }
    return error
}

internal fun classifyStreamResourceError(
    stage: PlaybackStage,
    reason: PlaybackReason,
    deltaFrames: Long? = null,
): ClassifiedPlaybackError = when (stage) {
    PlaybackStage.Duration -> when (reason) {
        PlaybackReason.ClockRejected -> ClassifiedPlaybackError(
            DiagnosticEvent.FORMAT_ERROR, stage, reason, "音频分片校验失败，请重试或切换音质", deltaFrames,
        )
        PlaybackReason.InvalidManifest -> ClassifiedPlaybackError(
            DiagnosticEvent.FORMAT_ERROR, stage, reason, "音频清单异常，请重试", deltaFrames,
        )
        PlaybackReason.EarlyEnd -> ClassifiedPlaybackError(
            DiagnosticEvent.PLAYBACK_ERROR, stage, reason, "音频流提前中断，请重试", deltaFrames,
        )
        else -> ClassifiedPlaybackError(
            DiagnosticEvent.FORMAT_ERROR, stage, reason, "音频时长校验失败，请重试", deltaFrames,
        )
    }
    PlaybackStage.Init -> ClassifiedPlaybackError(
        DiagnosticEvent.FORMAT_ERROR, stage, reason, "音频初始化段无效，请重试", deltaFrames,
    )
    PlaybackStage.Fetch -> when (reason) {
        PlaybackReason.Timeout -> ClassifiedPlaybackError(
            DiagnosticEvent.NETWORK_ERROR, stage, reason, "音频加载超时，请检查网络后重试", deltaFrames,
        )
        PlaybackReason.ShortRead -> ClassifiedPlaybackError(
            DiagnosticEvent.NETWORK_ERROR, stage, reason, "音频流读取不完整，请重试", deltaFrames,
        )
        else -> ClassifiedPlaybackError(
            DiagnosticEvent.NETWORK_ERROR, stage, reason, "音频加载失败，请检查网络或播放权限", deltaFrames,
        )
    }
    PlaybackStage.Decode -> ClassifiedPlaybackError(
        DiagnosticEvent.DECODER_ERROR, stage, reason, "音频格式或解码失败", deltaFrames,
    )
    PlaybackStage.Output -> ClassifiedPlaybackError(
        DiagnosticEvent.PLAYBACK_ERROR, stage, reason, "音频输出失败", deltaFrames,
    )
}

@OptIn(UnstableApi::class)
internal fun classifyPlaybackError(error: PlaybackException): ClassifiedPlaybackError {
    findStreamResourceException(error)?.let {
        return classifyStreamResourceError(it.stage, it.reason, it.deltaFrames)
    }
    val stageName = error.extras.getString(EXTRA_STAGE)
    val reasonName = error.extras.getString(EXTRA_REASON)
    if (stageName != null && reasonName != null) {
        val stage = runCatching { PlaybackStage.valueOf(stageName) }.getOrNull()
        val reason = runCatching { PlaybackReason.valueOf(reasonName) }.getOrNull()
        if (stage != null && reason != null) {
            val delta = if (error.extras.containsKey(EXTRA_DELTA_FRAMES)) error.extras.getLong(EXTRA_DELTA_FRAMES) else null
            return classifyStreamResourceError(stage, reason, delta)
        }
    }
    return when (error.errorCode) {
        PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED,
        PlaybackException.ERROR_CODE_AUDIO_TRACK_WRITE_FAILED,
        PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_INIT_FAILED,
        PlaybackException.ERROR_CODE_AUDIO_TRACK_OFFLOAD_WRITE_FAILED,
        -> ClassifiedPlaybackError(
            DiagnosticEvent.PLAYBACK_ERROR, PlaybackStage.Output, PlaybackReason.Device, "音频输出失败",
        )
        PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT -> ClassifiedPlaybackError(
            DiagnosticEvent.NETWORK_ERROR, PlaybackStage.Fetch, PlaybackReason.Timeout, "音频加载超时，请检查网络后重试",
        )
        in 2000..2999 -> ClassifiedPlaybackError(
            DiagnosticEvent.NETWORK_ERROR, PlaybackStage.Fetch, PlaybackReason.Request, "音频加载失败，请检查网络或播放权限",
        )
        in 3000..3999 -> ClassifiedPlaybackError(
            DiagnosticEvent.FORMAT_ERROR, PlaybackStage.Decode, PlaybackReason.Open, "音频格式或解码失败",
        )
        in 4000..4999 -> ClassifiedPlaybackError(
            DiagnosticEvent.DECODER_ERROR, PlaybackStage.Decode, PlaybackReason.Open, "音频格式或解码失败",
        )
        else -> ClassifiedPlaybackError(
            DiagnosticEvent.PLAYBACK_ERROR, PlaybackStage.Output, PlaybackReason.Device, "音频输出失败",
        )
    }
}
