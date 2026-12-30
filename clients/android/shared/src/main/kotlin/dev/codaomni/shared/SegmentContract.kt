// 平台无关的分段时间轴、清单编解码与错误分类契约，保持纯 Kotlin 离线独立并对齐核心规则。
package dev.codaomni.shared

import kotlin.math.ceil

const val SEGMENT_ERROR_HEADER = "x-coda-segment-error"
const val REMEASURE_TAG = "#CODA-REMEASURE:1"
const val MAX_SEGMENTS = 4096
const val MAX_SEGMENT_SECONDS = 600.0
const val EARLY_END_GUARD_MS = 1500L
private const val NANOS_PER_SEC = 1_000_000_000L
private const val MAX_PART_NANOS = 600L * NANOS_PER_SEC

enum class PlaybackStage {
    Init,
    Fetch,
    Duration,
    Decode,
    Output,
}

enum class PlaybackReason {
    Request,
    Timeout,
    Rejected,
    InvalidLength,
    ShortRead,
    InvalidManifest,
    ClockRejected,
    Open,
    Seek,
    Incomplete,
    FrameMismatch,
    Empty,
    EarlyEnd,
    Device,
}

enum class SegmentError(val headerValue: String) {
    FETCH("fetch"),
    TIMEOUT("timeout"),
    CLOCK("clock");

    fun toStageReason(): Pair<PlaybackStage, PlaybackReason> = when (this) {
        CLOCK -> PlaybackStage.Duration to PlaybackReason.ClockRejected
        TIMEOUT -> PlaybackStage.Fetch to PlaybackReason.Timeout
        FETCH -> PlaybackStage.Fetch to PlaybackReason.Rejected
    }

    companion object {
        fun fromHeader(value: String?): SegmentError? = when (value) {
            "fetch" -> FETCH
            "timeout" -> TIMEOUT
            "clock" -> CLOCK
            else -> null
        }

        fun fromNativeCode(code: String?): SegmentError = when (code) {
            "native-timeout" -> TIMEOUT
            else -> FETCH
        }
    }
}

class SegmentFailureException(
    val error: SegmentError,
) : RuntimeException(error.headerValue)

fun classifyHttpStatus(status: Int, headerValue: String?): Pair<PlaybackStage, PlaybackReason> {
    val tagged = SegmentError.fromHeader(headerValue)
    return when {
        status == 502 && tagged != null -> tagged.toStageReason()
        status == 408 || status == 504 -> PlaybackStage.Fetch to PlaybackReason.Timeout
        else -> PlaybackStage.Fetch to PlaybackReason.Rejected
    }
}

sealed class TimelineIssue {
    data object InvalidManifest : TimelineIssue()
    data object Incomplete : TimelineIssue()
    data class FrameMismatch(val delta: Long) : TimelineIssue()
    data object ReadFailed : TimelineIssue()
    data object Empty : TimelineIssue()
    data object EarlyEnd : TimelineIssue()

    fun toStageReason(): Triple<PlaybackStage, PlaybackReason, Long?> = when (this) {
        InvalidManifest -> Triple(PlaybackStage.Duration, PlaybackReason.InvalidManifest, null)
        Incomplete -> Triple(PlaybackStage.Decode, PlaybackReason.Incomplete, null)
        is FrameMismatch -> Triple(PlaybackStage.Decode, PlaybackReason.FrameMismatch, delta)
        ReadFailed -> Triple(PlaybackStage.Fetch, PlaybackReason.Request, null)
        Empty -> Triple(PlaybackStage.Decode, PlaybackReason.Empty, null)
        EarlyEnd -> Triple(PlaybackStage.Duration, PlaybackReason.EarlyEnd, null)
    }
}

enum class TimelineEnd {
    Estimated,
    Measured;

    fun afterDrain(failed: Boolean, playedMs: Long, totalMs: Long): TimelineIssue? = when {
        failed -> TimelineIssue.ReadFailed
        playedMs <= 0L -> TimelineIssue.Empty
        this == Estimated && playedMs + EARLY_END_GUARD_MS < totalMs -> TimelineIssue.EarlyEnd
        else -> null
    }
}

data class SeekPoint(val index: Int, val skipFrames: Long)

sealed class TimelineVerifyResult {
    data class Ok(val end: TimelineEnd) : TimelineVerifyResult()
    data class Err(val issue: TimelineIssue) : TimelineVerifyResult()
}

private fun checkedPartNanos(seconds: Double): Long? {
    if (!seconds.isFinite() || seconds <= 0.0 || seconds > MAX_SEGMENT_SECONDS) return null
    val nanos = Math.round(seconds * NANOS_PER_SEC)
    return nanos.takeIf { it in 1L..MAX_PART_NANOS }
}

private fun nanosToFrames(nanos: Long, rateHz: Int): Long {
    val secs = nanos / NANOS_PER_SEC
    val sub = nanos % NANOS_PER_SEC
    return secs * rateHz.toLong() + (sub * rateHz.toLong() + 500_000_000L) / NANOS_PER_SEC
}

class SegmentTimeline private constructor(
    private var parts: LongArray,
    private var ends: LongArray,
    private var remeasure: Boolean,
) {
    val count: Int get() = ends.size
    val remeasures: Boolean get() = remeasure

    fun partSeconds(index: Int): Double? = parts.getOrNull(index)?.let { it.toDouble() / NANOS_PER_SEC }

    fun rawDurationMs(): Long = endNanos() / 1_000_000L

    fun startFrames(index: Int, rateHz: Int): Long {
        require(rateHz > 0)
        require(index in parts.indices) { "分片下标越界" }
        return nanosToFrames(startNanos(index), rateHz)
    }

    fun startMs(index: Int, rateHz: Int): Long {
        require(rateHz > 0)
        require(index in parts.indices) { "分片下标越界" }
        val start = startNanos(index)
        val totalNanos = if (remeasure) {
            Math.round(nanosToFrames(start, rateHz).toDouble() / rateHz.toDouble() * NANOS_PER_SEC)
        } else {
            start
        }
        return totalNanos / 1_000_000L
    }

    private fun startNanos(index: Int): Long = if (index == 0) 0L else ends[index - 1]
    private fun endNanos(): Long = ends[ends.lastIndex]

    fun replacePart(index: Int, seconds: Double): Boolean {
        val updated = checkedPartNanos(seconds) ?: throw IllegalArgumentException("无效分片时长")
        require(index in parts.indices) { "分片下标越界" }
        if (parts[index] == updated) return false
        parts[index] = updated
        var total = startNanos(index)
        for (i in index until parts.size) {
            total += parts[i]
            ends[i] = total
        }
        return true
    }

    fun refresh(updated: SegmentTimeline): TimelineIssue? {
        if (!remeasure || !updated.remeasure || updated.count != count) {
            return TimelineIssue.InvalidManifest
        }
        parts = updated.parts.copyOf()
        ends = updated.ends.copyOf()
        remeasure = updated.remeasure
        return null
    }

    fun durationMs(rateHz: Int): Long {
        require(rateHz > 0)
        val totalNanos = if (remeasure) {
            Math.round(nanosToFrames(endNanos(), rateHz).toDouble() / rateHz.toDouble() * NANOS_PER_SEC)
        } else {
            endNanos()
        }
        return totalNanos / 1_000_000L
    }

    fun locate(targetMs: Long, rateHz: Int): SeekPoint =
        locateNanos(targetMs.coerceAtLeast(0L) * 1_000_000L, rateHz)

    fun locateNanos(targetNanos: Long, rateHz: Int): SeekPoint {
        require(rateHz > 0)
        val clamped = minOf(targetNanos.coerceAtLeast(0L), endNanos())
        val targetFrame = nanosToFrames(clamped, rateHz)
        var lo = 0
        var hi = ends.size
        while (lo < hi) {
            val mid = (lo + hi) ushr 1
            if (nanosToFrames(ends[mid], rateHz) <= targetFrame) lo = mid + 1 else hi = mid
        }
        val index = minOf(lo, ends.lastIndex)
        return SeekPoint(index, targetFrame - nanosToFrames(startNanos(index), rateHz))
    }

    fun verify(
        first: Int,
        complete: Boolean,
        rateHz: Int,
        channels: Int,
        samples: Long,
        packetSamples: Int,
    ): TimelineVerifyResult {
        require(rateHz > 0 && channels > 0)
        if (first !in 0 until count || !complete) {
            return TimelineVerifyResult.Err(TimelineIssue.Incomplete)
        }
        if (!remeasure) {
            return TimelineVerifyResult.Ok(TimelineEnd.Estimated)
        }
        val expected = nanosToFrames(endNanos() - startNanos(first), rateHz)
        val ch = channels.toLong()
        val actual = samples / ch
        val packet = packetSamples.toLong() / ch
        val padded = packet > 0L && run {
            val rem = expected % packet
            val next = if (rem == 0L) expected else expected + (packet - rem)
            next == actual
        }
        if (expected == 0L || (actual != expected && !padded) || samples % ch != 0L) {
            return TimelineVerifyResult.Err(TimelineIssue.FrameMismatch(actual - expected))
        }
        return TimelineVerifyResult.Ok(TimelineEnd.Measured)
    }

    fun toHlsPlaylist(): String {
        val longest = ceil(parts.max().toDouble() / NANOS_PER_SEC).toLong()
        return buildString {
            append("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-PLAYLIST-TYPE:VOD\n")
            append("#EXT-X-TARGETDURATION:$longest\n#EXT-X-MEDIA-SEQUENCE:0\n")
            append("#EXT-X-MAP:URI=\"init.mp4\"\n")
            if (remeasure) append("$REMEASURE_TAG\n")
            for (i in parts.indices) {
                val sec = parts[i] / NANOS_PER_SEC
                val sub = (parts[i] % NANOS_PER_SEC).toString().padStart(9, '0')
                append("#EXTINF:$sec.$sub,\nseg/$i.m4s\n")
            }
            append("#EXT-X-ENDLIST\n")
        }
    }

    companion object {
        fun fromNanos(parts: LongArray, remeasure: Boolean): SegmentTimeline? {
            if (parts.isEmpty() || parts.size > MAX_SEGMENTS) return null
            val ends = LongArray(parts.size)
            var total = 0L
            for (i in parts.indices) {
                val part = parts[i]
                if (part !in 1L..MAX_PART_NANOS) return null
                total += part
                ends[i] = total
            }
            return SegmentTimeline(parts.copyOf(), ends, remeasure)
        }

        fun fromSeconds(durations: DoubleArray, remeasure: Boolean): SegmentTimeline? {
            if (durations.isEmpty() || durations.size > MAX_SEGMENTS) return null
            val nanos = LongArray(durations.size)
            for (i in durations.indices) {
                nanos[i] = checkedPartNanos(durations[i]) ?: return null
            }
            return fromNanos(nanos, remeasure)
        }

        fun parseHlsPlaylist(manifest: String): SegmentTimeline? {
            val lines = manifest.lines()
            if (lines.firstOrNull() != "#EXTM3U" || lines.none { it == "#EXT-X-ENDLIST" }) return null
            val parts = ArrayList<Long>()
            for (line in lines) {
                if (line.startsWith("#EXTINF:")) {
                    val value = line.removePrefix("#EXTINF:").substringBefore(',').toDoubleOrNull() ?: return null
                    val nanos = checkedPartNanos(value) ?: return null
                    parts.add(nanos)
                }
            }
            return fromNanos(parts.toLongArray(), lines.any { it == REMEASURE_TAG })
        }
    }
}
