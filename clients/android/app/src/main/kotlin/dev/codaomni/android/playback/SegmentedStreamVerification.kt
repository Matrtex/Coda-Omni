// Android 分段播放终态核验与可证压缩编码时间戳对齐校验。
package dev.codaomni.android.playback

import androidx.media3.common.MimeTypes
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.SegmentTimeline
import dev.codaomni.shared.TimelineEnd
import dev.codaomni.shared.TimelineIssue
import dev.codaomni.shared.TimelineVerifyResult
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlin.math.abs

private val NON_COMPRESSED_CODEC_TAGS = setOf(
    "sowt", "twos", "lpcm", "ipcm", "fpcm", "raw ", "fl32", "fl64", "in24", "in32", "ulaw", "alaw",
    "alac", "fLaC",
)

private val COMPRESSED_CODEC_TAGS = setOf(
    "mp4a", "Opus", ".mp3", "mp3 ", "ac-3", "ec-3",
)

private val NON_COMPRESSED_MIME_TYPES = setOf(
    MimeTypes.AUDIO_RAW,
    MimeTypes.AUDIO_ALAC,
    MimeTypes.AUDIO_FLAC,
)

private val COMPRESSED_MIME_TYPES = setOf(
    MimeTypes.AUDIO_AAC,
    MimeTypes.AUDIO_OPUS,
    MimeTypes.AUDIO_MPEG,
    MimeTypes.AUDIO_MPEG_L1,
    MimeTypes.AUDIO_MPEG_L2,
    MimeTypes.AUDIO_AC3,
    MimeTypes.AUDIO_E_AC3,
    MimeTypes.AUDIO_E_AC3_JOC,
)

internal fun isProvablyCompressedCodec(initCodecTag: String?, inputMimeType: String?): Boolean {
    if (initCodecTag in NON_COMPRESSED_CODEC_TAGS || inputMimeType in NON_COMPRESSED_MIME_TYPES) {
        return false
    }
    return initCodecTag in COMPRESSED_CODEC_TAGS || inputMimeType in COMPRESSED_MIME_TYPES
}

internal fun isCompressedSeekPacketAlignment(
    timeline: SegmentTimeline,
    firstSegmentIndex: Int,
    seekSkipFrames: Long,
    targetMs: Long,
    rateHz: Int,
    packetFrames: Long,
    isCompressedCodec: Boolean,
    firstMediaPtsUs: Long?,
    delta: Long,
): Boolean {
    if (!isCompressedCodec || seekSkipFrames <= 0L || packetFrames <= 1L || rateHz <= 0) return false
    val firstPtsUs = firstMediaPtsUs ?: return false
    if (firstPtsUs < 0L) return false

    val segStartFrames = timeline.startFrames(firstSegmentIndex, rateHz)
    val targetUs = targetMs.coerceAtLeast(0L) * 1_000L
    val rem = seekSkipFrames % packetFrames
    val expectedDiscardExtra = if (rem != 0L) {
        packetFrames - rem
    } else {
        // rem == 0 仅当边界 AU 的微秒时间戳因非整微秒采样率向下截断严格小于 targetUs 时，
        // MediaCodecRenderer.isDecodeOnlyBuffer 才会整包丢弃该边界 AU（如 44.1 kHz 稀疏点）。
        val boundaryGlobalFrame = segStartFrames + seekSkipFrames
        val boundaryPtsUs = boundaryGlobalFrame * 1_000_000L / rateHz.toLong()
        if (boundaryPtsUs < targetUs) packetFrames else 0L
    }
    if (expectedDiscardExtra <= 0L || delta != -expectedDiscardExtra) return false

    // 必须具备首个解码输出缓冲的实际媒体时间戳证据，防止尾部或中段缺包借起始丢弃容差逃逸。
    if (firstPtsUs < targetUs) return false
    val expectedFirstGlobalFrame = segStartFrames + seekSkipFrames + expectedDiscardExtra
    val expectedFirstPtsUs = expectedFirstGlobalFrame * 1_000_000L / rateHz.toLong()
    val maxPtsSlackUs = 1_000_000L / rateHz.toLong() + 10L
    return abs(firstPtsUs - expectedFirstPtsUs) <= maxPtsSlackUs
}

internal suspend fun verifySegmentedTerminal(
    session: SegmentedStreamSession,
    playedMs: Long,
): Long {
    currentCoroutineContext().ensureActive()
    val snap = session.snapshot()
    val existing = snap.timeline ?: return playedMs
    if (existing.remeasures) {
        val updated = fetchParsedManifest(session.manifestUrl, PlaybackStage.Duration)
        session.updateTimelineAfterTerminalRefresh(snap.runGeneration, updated)
    }
    val latest = session.snapshot()
    val timeline = latest.timeline ?: return playedMs
    val rate = latest.sampleRateHz
    val totalMs = if (rate != null && rate > 0) timeline.durationMs(rate) else timeline.rawDurationMs()

    if (latest.sawAudioSinkBuffer && rate != null && rate > 0 && latest.channels > 0) {
        val totalSamples = latest.decodedPcmSamples + latest.seekSkipFrames * latest.channels.toLong()
        val actualPlayedMs = timeline.startMs(latest.firstSegmentIndex, rate) +
            ((latest.decodedPcmSamples / latest.channels.toLong()) + latest.seekSkipFrames) * 1000L / rate.toLong()
        val provablePacketFrames = latest.provablePacketFrames()
        val verifyPacketSamples = if (provablePacketFrames > 0L) {
            (provablePacketFrames * latest.channels.toLong()).coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
        } else 0
        when (val result = timeline.verify(
            first = latest.firstSegmentIndex,
            complete = latest.reachedFinalSegmentEnd,
            rateHz = rate,
            channels = latest.channels,
            samples = totalSamples,
            packetSamples = verifyPacketSamples,
        )) {
            is TimelineVerifyResult.Err -> {
                val issue = result.issue
                val isCompressed = isProvablyCompressedCodec(latest.initCodecTag, latest.inputMimeType)
                val media3SeekQuantization = latest.seekSkipFrames > 0L &&
                    issue is TimelineIssue.FrameMismatch &&
                    (abs(issue.delta) == 1L ||
                        isCompressedSeekPacketAlignment(
                            timeline = timeline,
                            firstSegmentIndex = latest.firstSegmentIndex,
                            seekSkipFrames = latest.seekSkipFrames,
                            targetMs = latest.committedTargetMs,
                            rateHz = rate,
                            packetFrames = provablePacketFrames,
                            isCompressedCodec = isCompressed,
                            firstMediaPtsUs = latest.firstMediaPtsUs,
                            delta = issue.delta,
                        ))
                if (!media3SeekQuantization) throw issue.toStreamResourceException()
            }
            is TimelineVerifyResult.Ok -> {
                result.end.afterDrain(failed = false, playedMs = actualPlayedMs, totalMs = totalMs)?.let {
                    throw it.toStreamResourceException()
                }
            }
        }
    } else if (!latest.seekAtEnd) {
        if (!latest.reachedFinalSegmentEnd) {
            throw TimelineIssue.Incomplete.toStreamResourceException()
        }
        // 非显式定位到流末尾时零解码 PCM 输出属于空解码故障，#CODA-REMEASURE:1 与旧流均不得静默判完播。
        throw TimelineIssue.Empty.toStreamResourceException()
    }
    return totalMs
}
