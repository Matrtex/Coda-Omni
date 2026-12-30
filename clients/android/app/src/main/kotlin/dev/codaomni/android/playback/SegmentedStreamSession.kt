// Android 分段流会话状态、分片连续字节覆盖追踪与活跃会话注册表。
package dev.codaomni.android.playback

import androidx.media3.common.C
import dev.codaomni.shared.InitAudioInfo
import dev.codaomni.shared.SeekPoint
import dev.codaomni.shared.SegmentTimeline
import dev.codaomni.shared.StreamResourceException
import dev.codaomni.shared.streamResourceAllowed
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

internal const val DEFAULT_SEGMENT_SAMPLE_RATE_HZ = 48_000

internal data class ResolvedSegmentSeek(
    val timeline: SegmentTimeline,
    val point: SeekPoint,
    val durationMs: Long,
    val targetMs: Long,
)

internal class SegmentedStreamSession(val manifestUrl: String) {
    private val lock = Any()
    private var timeline: SegmentTimeline? = null
    private var sampleRateHz: Int? = null
    private var channels: Int = 0
    private var initCodecTag: String? = null
    private var initDefaultSampleDuration: Long = 0L
    private var inputMimeType: String? = null
    private var observedFullChunkCount: Int = 0
    private var observedFullPacketSamples: Int = 0
    private var firstMediaPtsUs: Long? = null
    private var firstSegmentIndex: Int = 0
    private var seekSkipFrames: Long = 0L
    private var decodedPcmSamples: Long = 0L
    private var sawAudioSinkBuffer: Boolean = false
    private var reachedFinalSegmentEnd: Boolean = false
    private var segmentCoverageRunGen: Long = -1L
    private var segmentCoverageIndex: Int = -1
    private var segmentExpectedTotalBytes: Long = -1L
    private var segmentContiguousEnd: Long = 0L
    private var seekAtEnd: Boolean = false
    private var seekGeneration: Long = 0L
    private var activeRunGeneration: Long = 0L
    private var lastSeekPoint: SeekPoint? = null
    private var lastFailure: StreamResourceException? = null
    private var pendingCommitGen: Long? = null
    private var pendingOriginalTargetMs: Long? = null
    private var pendingCommittedTargetMs: Long? = null
    private var pendingPreCommitReselect: Boolean = false
    private var committedBaseMs: Long = 0L
    private var highWaterPositionMs: Long = 0L
    @Volatile
    private var onPreCommitReselect: ((Long, Long) -> Unit)? = null

    data class Snapshot(
        val timeline: SegmentTimeline?,
        val sampleRateHz: Int?,
        val channels: Int,
        val initCodecTag: String?,
        val initDefaultSampleDuration: Long,
        val inputMimeType: String?,
        val observedFullPacketSamples: Int,
        val firstMediaPtsUs: Long?,
        val committedTargetMs: Long,
        val firstSegmentIndex: Int,
        val seekSkipFrames: Long,
        val decodedPcmSamples: Long,
        val sawAudioSinkBuffer: Boolean,
        val reachedFinalSegmentEnd: Boolean,
        val seekAtEnd: Boolean,
        val lastSeekPoint: SeekPoint?,
        val runGeneration: Long,
    ) {
        fun provablePacketFrames(): Long = when {
            initDefaultSampleDuration > 1L -> initDefaultSampleDuration
            channels > 0 && observedFullPacketSamples > 0 -> observedFullPacketSamples.toLong() / channels.toLong()
            else -> 0L
        }
    }

    fun setPreCommitReselectListener(listener: ((gen: Long, originalTargetMs: Long) -> Unit)?) {
        onPreCommitReselect = listener
    }

    fun onManifestLoaded(parsed: SegmentTimeline): Boolean {
        var reselectEvent: Pair<Long, Long>? = null
        synchronized(lock) {
            val existing = timeline
            if (existing == null) {
                timeline = parsed
            } else if (existing.remeasures) {
                val issue = existing.refresh(parsed)
                if (issue != null) {
                    val ex = issue.toStreamResourceException()
                    lastFailure = ex
                    throw ex
                }
            } else {
                return false
            }
            // 提交前若后台回填改写清单，按原目标检查选片与跳过帧数，未知前缀不冒充精确。
            val commitGen = pendingCommitGen
            val origTarget = pendingOriginalTargetMs
            val committedTarget = pendingCommittedTargetMs
            val currentTimeline = timeline
            if (commitGen != null && origTarget != null && committedTarget != null &&
                currentTimeline != null && currentTimeline.remeasures
            ) {
                val rate = sampleRateHz ?: DEFAULT_SEGMENT_SAMPLE_RATE_HZ
                val reselected = currentTimeline.locate(origTarget, rate)
                val newDuration = currentTimeline.durationMs(rate)
                val newTarget = origTarget.coerceIn(0L, newDuration)
                if (reselected.index != firstSegmentIndex || newTarget != committedTarget) {
                    pendingPreCommitReselect = true
                    reselectEvent = commitGen to origTarget
                } else if (!sawAudioSinkBuffer && reselected.skipFrames != seekSkipFrames) {
                    seekSkipFrames = reselected.skipFrames
                    lastSeekPoint = reselected
                }
            }
        }
        reselectEvent?.let { (gen, origTarget) ->
            onPreCommitReselect?.invoke(gen, origTarget)
            return true
        }
        return false
    }

    fun onInitAudioInfo(info: InitAudioInfo?) {
        if (info == null) return
        synchronized(lock) {
            if (info.sampleRateHz > 0 && sampleRateHz == null) sampleRateHz = info.sampleRateHz
            if (info.codecTag.isNotEmpty()) initCodecTag = info.codecTag
            if (info.defaultSampleDuration > 0L) initDefaultSampleDuration = info.defaultSampleDuration
        }
    }

    fun onInitSampleRate(rateHz: Int?) {
        if (rateHz == null || rateHz <= 0) return
        synchronized(lock) {
            if (sampleRateHz == null) sampleRateHz = rateHz
        }
    }

    fun onAudioInputMimeType(mimeType: String?) {
        if (mimeType.isNullOrBlank()) return
        synchronized(lock) {
            inputMimeType = mimeType
        }
    }

    fun onAudioConfigured(rateHz: Int, channelCount: Int) {
        synchronized(lock) {
            if (rateHz > 0) sampleRateHz = rateHz
            if (channelCount > 0) channels = channelCount
        }
    }

    fun onAudioSamplesConsumed(samples: Long, chunkSamples: Int, mediaPtsUs: Long = C.TIME_UNSET) {
        if (samples <= 0L) return
        synchronized(lock) {
            if (!sawAudioSinkBuffer) {
                sawAudioSinkBuffer = true
                if (mediaPtsUs >= 0L) firstMediaPtsUs = mediaPtsUs
            }
            decodedPcmSamples += samples
            if (chunkSamples > 0) {
                observedFullChunkCount++
                // 严禁以片内定位裁剪后的首个 PCM 缓冲推定包长：仅在从片首起播或第 2 个及以上完整缓冲处记录。
                if (observedFullPacketSamples == 0 && (seekSkipFrames == 0L || observedFullChunkCount >= 2)) {
                    observedFullPacketSamples = chunkSamples
                }
            }
        }
    }

    fun onAudioSinkFlushed() {
        synchronized(lock) {
            // 新定位媒体源在播放线程触发 AudioSink.flush/reset 时清零旧源残留计数，防止跨源污染帧校对。
            if (pendingCommitGen != null) {
                decodedPcmSamples = 0L
                sawAudioSinkBuffer = false
                observedFullChunkCount = 0
                observedFullPacketSamples = 0
                firstMediaPtsUs = null
            }
        }
    }

    fun activeRunGeneration(): Long = synchronized(lock) { activeRunGeneration }

    fun onSegmentBytesConsumed(
        runGen: Long,
        manifestUrl: String,
        index: Int,
        start: Long,
        end: Long,
        totalBytes: Long,
    ) {
        if (start < 0L || end <= start || totalBytes <= 0L || end > totalBytes) return
        synchronized(lock) {
            if (manifestUrl != this.manifestUrl || runGen != activeRunGeneration) return
            val count = timeline?.count ?: return
            if (index != count - 1) return
            if (segmentCoverageRunGen != runGen || segmentCoverageIndex != index) {
                segmentCoverageRunGen = runGen
                segmentCoverageIndex = index
                segmentExpectedTotalBytes = totalBytes
                segmentContiguousEnd = 0L
            } else if (segmentExpectedTotalBytes != totalBytes) {
                segmentExpectedTotalBytes = -1L
                segmentContiguousEnd = 0L
                return
            }
            if (start <= segmentContiguousEnd) {
                if (end > segmentContiguousEnd) segmentContiguousEnd = end
                val segUri = this.manifestUrl.substringBeforeLast('/') + "/seg/$index.m4s"
                if (segmentContiguousEnd == totalBytes && streamResourceAllowed(this.manifestUrl, segUri)) {
                    reachedFinalSegmentEnd = true
                }
            }
        }
    }

    fun onSegmentReadComplete(index: Int) {
        synchronized(lock) {
            val count = timeline?.count ?: return
            if (index == count - 1) reachedFinalSegmentEnd = true
        }
    }

    private fun resetSegmentCoverageLocked() {
        segmentCoverageRunGen = -1L
        segmentCoverageIndex = -1
        segmentExpectedTotalBytes = -1L
        segmentContiguousEnd = 0L
    }

    fun beginInitialRun(): Long = synchronized(lock) {
        seekGeneration++
        activeRunGeneration = seekGeneration
        firstSegmentIndex = 0
        seekSkipFrames = 0L
        decodedPcmSamples = 0L
        sawAudioSinkBuffer = false
        observedFullChunkCount = 0
        observedFullPacketSamples = 0
        firstMediaPtsUs = null
        reachedFinalSegmentEnd = false
        resetSegmentCoverageLocked()
        seekAtEnd = false
        lastSeekPoint = null
        lastFailure = null
        pendingCommitGen = activeRunGeneration
        pendingOriginalTargetMs = null
        pendingCommittedTargetMs = null
        pendingPreCommitReselect = false
        committedBaseMs = 0L
        highWaterPositionMs = 0L
        activeRunGeneration
    }

    fun nextSeekGeneration(): Long = synchronized(lock) { ++seekGeneration }

    fun isCurrentSeek(gen: Long): Boolean = synchronized(lock) { gen == seekGeneration }

    fun applySeekResult(gen: Long, resolved: ResolvedSegmentSeek, requestedTargetMs: Long): Boolean = synchronized(lock) {
        if (gen != seekGeneration) return false
        timeline = resolved.timeline
        activeRunGeneration = gen
        firstSegmentIndex = resolved.point.index
        seekSkipFrames = resolved.point.skipFrames
        decodedPcmSamples = 0L
        sawAudioSinkBuffer = false
        observedFullChunkCount = 0
        observedFullPacketSamples = 0
        firstMediaPtsUs = null
        reachedFinalSegmentEnd = false
        resetSegmentCoverageLocked()
        seekAtEnd = requestedTargetMs >= resolved.durationMs
        lastSeekPoint = resolved.point
        lastFailure = null
        pendingCommitGen = gen
        pendingOriginalTargetMs = requestedTargetMs.coerceAtLeast(0L)
        pendingCommittedTargetMs = resolved.targetMs
        pendingPreCommitReselect = false
        committedBaseMs = resolved.targetMs
        highWaterPositionMs = resolved.targetMs
        true
    }

    fun applyLegacySeekPosition(
        positionMs: Long,
        parsed: SegmentTimeline,
        rateHz: Int,
        resetFinalSegmentEnd: Boolean = false,
    ) {
        synchronized(lock) {
            val target = positionMs.coerceAtLeast(0L)
            val duration = parsed.durationMs(rateHz)
            val point = parsed.locate(target, rateHz)
            seekGeneration++
            activeRunGeneration = seekGeneration
            timeline = parsed
            sampleRateHz = rateHz
            firstSegmentIndex = point.index
            seekSkipFrames = point.skipFrames
            decodedPcmSamples = 0L
            sawAudioSinkBuffer = false
            observedFullChunkCount = 0
            observedFullPacketSamples = 0
            firstMediaPtsUs = null
            if (resetFinalSegmentEnd) {
                reachedFinalSegmentEnd = false
                resetSegmentCoverageLocked()
            }
            seekAtEnd = target >= duration
            lastSeekPoint = point
            lastFailure = null
            pendingCommitGen = activeRunGeneration
            pendingOriginalTargetMs = null
            pendingCommittedTargetMs = null
            pendingPreCommitReselect = false
            committedBaseMs = target.coerceIn(0L, duration)
            highWaterPositionMs = committedBaseMs
        }
    }

    fun consumePreCommitReselect(): Long? = synchronized(lock) {
        if (!pendingPreCommitReselect) return null
        val orig = pendingOriginalTargetMs
        pendingPreCommitReselect = false
        orig
    }

    fun markCommitted(gen: Long? = null) {
        synchronized(lock) {
            if (gen != null && gen != activeRunGeneration) return
            pendingCommitGen = null
            pendingOriginalTargetMs = null
            pendingCommittedTargetMs = null
            pendingPreCommitReselect = false
        }
    }

    fun recordObservedPosition(rawPositionMs: Long): Long = synchronized(lock) {
        val clampedRaw = rawPositionMs.coerceAtLeast(0L)
        val rate = sampleRateHz
        val decodedCap = when {
            seekAtEnd -> committedBaseMs
            sawAudioSinkBuffer && rate != null && rate > 0 && channels > 0 ->
                committedBaseMs + (decodedPcmSamples / channels.toLong()) * 1000L / rate.toLong()
            else -> null
        }
        val effective = if (decodedCap != null) minOf(clampedRaw, decodedCap) else clampedRaw
        if (effective > highWaterPositionMs) highWaterPositionMs = effective
        highWaterPositionMs
    }

    fun updateTimelineAfterTerminalRefresh(runGen: Long, refreshed: SegmentTimeline): Boolean = synchronized(lock) {
        if (runGen != activeRunGeneration) return false
        val existing = timeline
        if (existing != null && existing.remeasures) {
            val issue = existing.refresh(refreshed)
            if (issue != null) {
                val ex = issue.toStreamResourceException()
                lastFailure = ex
                throw ex
            }
        } else {
            timeline = refreshed
        }
        true
    }

    fun currentTimeline(): SegmentTimeline? = synchronized(lock) { timeline }

    fun currentSampleRateHz(): Int? = synchronized(lock) { sampleRateHz }

    fun effectiveDurationMs(): Long? = synchronized(lock) {
        val tl = timeline ?: return null
        val rate = sampleRateHz
        if (rate != null && rate > 0) tl.durationMs(rate) else tl.rawDurationMs()
    }

    fun lastSeekPoint(): SeekPoint? = synchronized(lock) { lastSeekPoint }

    fun snapshot(): Snapshot = synchronized(lock) {
        Snapshot(
            timeline = timeline,
            sampleRateHz = sampleRateHz,
            channels = channels,
            initCodecTag = initCodecTag,
            initDefaultSampleDuration = initDefaultSampleDuration,
            inputMimeType = inputMimeType,
            observedFullPacketSamples = observedFullPacketSamples,
            firstMediaPtsUs = firstMediaPtsUs,
            committedTargetMs = committedBaseMs,
            firstSegmentIndex = firstSegmentIndex,
            seekSkipFrames = seekSkipFrames,
            decodedPcmSamples = decodedPcmSamples,
            sawAudioSinkBuffer = sawAudioSinkBuffer,
            reachedFinalSegmentEnd = reachedFinalSegmentEnd,
            seekAtEnd = seekAtEnd,
            lastSeekPoint = lastSeekPoint,
            runGeneration = activeRunGeneration,
        )
    }

    fun recordFailure(ex: StreamResourceException) {
        synchronized(lock) { lastFailure = ex }
    }

    fun peekFailure(): StreamResourceException? = synchronized(lock) { lastFailure }
}

internal class SegmentedSessionRegistry {
    private val sessions = ConcurrentHashMap<String, SegmentedStreamSession>()

    fun getOrCreate(manifestUrl: String): SegmentedStreamSession =
        sessions.computeIfAbsent(manifestUrl) { SegmentedStreamSession(it) }

    fun getIfPresent(manifestUrl: String?): SegmentedStreamSession? =
        if (manifestUrl == null) null else sessions[manifestUrl]

    fun remove(manifestUrl: String?) {
        if (manifestUrl != null) sessions.remove(manifestUrl)
    }

    fun clear() = sessions.clear()
}

internal class ActiveManifestHolder {
    @Volatile
    var url: String? = null

    val seekQuiesced = AtomicBoolean(false)
    val clearQuiesceOnNextFlush = AtomicBoolean(false)
    val resumeSinkAfterQuiesceFlush = AtomicBoolean(false)
}
