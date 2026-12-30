// Android Media3 分段音频接收器：负责在播跳播静默止旧、真实采样计数、包长采样与只读观测挂钩。
package dev.codaomni.android.playback

import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import java.nio.ByteBuffer

internal interface AudioSinkObserver {
    fun onPcmWritten(
        manifestUrl: String?,
        buffer: ByteBuffer,
        offset: Int,
        length: Int,
        sampleRateHz: Int,
        channels: Int,
        presentationTimeUs: Long,
        elapsedNs: Long,
    ) {}

    fun onPositionSample(manifestUrl: String?, positionUs: Long, elapsedNs: Long) {}

    fun onLifecycle(manifestUrl: String?, event: String, elapsedNs: Long) {}
}

@OptIn(UnstableApi::class)
internal class SegmentedAudioSink(
    delegate: AudioSink,
    private val activeManifest: ActiveManifestHolder,
    private val sessions: SegmentedSessionRegistry,
) : ForwardingAudioSink(delegate) {
    companion object {
        @Volatile
        internal var observer: AudioSinkObserver? = null
    }

    private var pcm = false
    private var sampleRate = 0
    private var channelCount = 0
    private var bytesPerSample = 0
    private var outputStreamOffsetUs = 0L
    private var quiescePaused = false

    override fun setOutputStreamOffsetUs(outputStreamOffsetUs: Long) {
        this.outputStreamOffsetUs = if (outputStreamOffsetUs == C.TIME_UNSET) 0L else outputStreamOffsetUs
        super.setOutputStreamOffsetUs(outputStreamOffsetUs)
    }

    private fun releasePendingQuiesceIfArmed(): Boolean {
        if (activeManifest.clearQuiesceOnNextFlush.compareAndSet(true, false)) {
            activeManifest.seekQuiesced.set(false)
            quiescePaused = false
            return true
        }
        return false
    }

    private fun enforceQuiesceIfNeeded(): Boolean {
        if (activeManifest.seekQuiesced.get()) {
            if (!quiescePaused) {
                quiescePaused = true
                super.pause()
                observer?.onLifecycle(activeManifest.url, "QUIESCE_PAUSE", SystemClock.elapsedRealtimeNanos())
            }
            return true
        }
        if (quiescePaused) {
            quiescePaused = false
        }
        return false
    }

    override fun configure(inputFormat: Format, specifiedBufferSize: Int, outputChannels: IntArray?) {
        releasePendingQuiesceIfArmed()
        activeManifest.resumeSinkAfterQuiesceFlush.set(false)
        super.configure(inputFormat, specifiedBufferSize, outputChannels)
        pcm = inputFormat.sampleMimeType == MimeTypes.AUDIO_RAW
        sampleRate = inputFormat.sampleRate
        channelCount = inputFormat.channelCount
        bytesPerSample = if (pcm && channelCount > 0 && inputFormat.pcmEncoding != Format.NO_VALUE) {
            val frameSize = Util.getPcmFrameSize(inputFormat.pcmEncoding, channelCount)
            if (frameSize > 0) frameSize / channelCount else 0
        } else 0
        if (pcm && sampleRate > 0 && channelCount > 0) {
            sessions.getIfPresent(activeManifest.url)?.onAudioConfigured(sampleRate, channelCount)
        }
    }

    override fun handleBuffer(buffer: ByteBuffer, presentationTimeUs: Long, encodedAccessUnitCount: Int): Boolean {
        if (enforceQuiesceIfNeeded()) return false
        val before = buffer.position()
        val initialRemaining = buffer.remaining()
        val hasData = pcm && initialRemaining > 0
        if (hasData) SegmentTiming.decoded()
        val handled = super.handleBuffer(buffer, presentationTimeUs, encodedAccessUnitCount)
        if (hasData && bytesPerSample > 0) {
            val consumedBytes = buffer.position() - before
            if (consumedBytes > 0) {
                observer?.onPcmWritten(
                    activeManifest.url,
                    buffer,
                    before,
                    consumedBytes,
                    sampleRate,
                    channelCount,
                    presentationTimeUs,
                    SystemClock.elapsedRealtimeNanos(),
                )
                val samples = consumedBytes.toLong() / bytesPerSample.toLong()
                // 仅在完整缓冲起点记录单访问单元解码样本数，且首缓冲裁切交由会话侧过滤，绝不以裁切首包推定包长。
                val packet = if (encodedAccessUnitCount > 0 && before == 0) {
                    (initialRemaining.toLong() / bytesPerSample.toLong() / encodedAccessUnitCount.toLong()).toInt()
                } else 0
                val mediaPtsUs = if (presentationTimeUs == C.TIME_UNSET) {
                    C.TIME_UNSET
                } else {
                    presentationTimeUs - outputStreamOffsetUs
                }
                sessions.getIfPresent(activeManifest.url)?.onAudioSamplesConsumed(samples, packet, mediaPtsUs)
            }
        }
        return handled
    }

    override fun getCurrentPositionUs(sourceEnded: Boolean): Long {
        enforceQuiesceIfNeeded()
        val posUs = super.getCurrentPositionUs(sourceEnded)
        val obs = observer
        if (obs != null && posUs != AudioSink.CURRENT_POSITION_NOT_SET) {
            obs.onPositionSample(activeManifest.url, posUs, SystemClock.elapsedRealtimeNanos())
        }
        return posUs
    }

    override fun play() {
        if (enforceQuiesceIfNeeded()) return
        activeManifest.resumeSinkAfterQuiesceFlush.set(false)
        observer?.onLifecycle(activeManifest.url, "PLAY", SystemClock.elapsedRealtimeNanos())
        super.play()
    }

    override fun pause() {
        quiescePaused = false
        activeManifest.resumeSinkAfterQuiesceFlush.set(false)
        observer?.onLifecycle(activeManifest.url, "PAUSE", SystemClock.elapsedRealtimeNanos())
        super.pause()
    }

    override fun flush() {
        val wasQuiescePaused = quiescePaused
        val releasedQuiesce = releasePendingQuiesceIfArmed()
        val shouldResumeSink = activeManifest.resumeSinkAfterQuiesceFlush.getAndSet(false)
        quiescePaused = false
        observer?.onLifecycle(activeManifest.url, "FLUSH", SystemClock.elapsedRealtimeNanos())
        super.flush()
        sessions.getIfPresent(activeManifest.url)?.onAudioSinkFlushed()
        if (wasQuiescePaused && releasedQuiesce && shouldResumeSink) {
            observer?.onLifecycle(activeManifest.url, "PLAY", SystemClock.elapsedRealtimeNanos())
            super.play()
        }
    }

    override fun reset() {
        releasePendingQuiesceIfArmed()
        activeManifest.resumeSinkAfterQuiesceFlush.set(false)
        quiescePaused = false
        observer?.onLifecycle(activeManifest.url, "RESET", SystemClock.elapsedRealtimeNanos())
        super.reset()
        sessions.getIfPresent(activeManifest.url)?.onAudioSinkFlushed()
    }
}
