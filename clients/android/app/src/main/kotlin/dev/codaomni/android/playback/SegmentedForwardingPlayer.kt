// Android Media3 分段转发播放器与音频接收器：负责提交前按原目标重选、提交后不倒跳、就绪态与终态核验。
package dev.codaomni.android.playback

import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.DeviceInfo
import androidx.media3.common.Format
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Metadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.TrackSelectionParameters
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.ForwardingAudioSink
import androidx.media3.exoplayer.source.MediaSource
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.StreamResourceException
import dev.codaomni.shared.isStreamRoute
import dev.codaomni.shared.streamResourceAllowed
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList

@OptIn(UnstableApi::class)
internal class SegmentedAudioSink(
    delegate: AudioSink,
    private val activeManifest: ActiveManifestHolder,
    private val sessions: SegmentedSessionRegistry,
) : ForwardingAudioSink(delegate) {
    private var pcm = false
    private var sampleRate = 0
    private var channelCount = 0
    private var bytesPerSample = 0

    override fun configure(inputFormat: Format, specifiedBufferSize: Int, outputChannels: IntArray?) {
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
        val before = buffer.position()
        val hasData = pcm && buffer.hasRemaining()
        if (hasData) SegmentTiming.decoded()
        val handled = super.handleBuffer(buffer, presentationTimeUs, encodedAccessUnitCount)
        if (hasData && bytesPerSample > 0) {
            val consumedBytes = buffer.position() - before
            if (consumedBytes > 0) {
                val samples = consumedBytes.toLong() / bytesPerSample.toLong()
                val packet = if (encodedAccessUnitCount > 0) {
                    (samples / encodedAccessUnitCount.toLong()).toInt()
                } else 0
                sessions.getIfPresent(activeManifest.url)?.onAudioSamplesConsumed(samples, packet)
            }
        }
        return handled
    }

    override fun flush() {
        super.flush()
        sessions.getIfPresent(activeManifest.url)?.onAudioSinkFlushed()
    }

    override fun reset() {
        super.reset()
        sessions.getIfPresent(activeManifest.url)?.onAudioSinkFlushed()
    }
}

// 显式转发全部 Player.Listener 回调，避免 Kotlin 接口委托跳过 Java default 方法导致 isPlaying 等事件丢失。
@OptIn(UnstableApi::class)
private open class DelegatingPlayerListener(
    protected val delegate: Player.Listener,
) : Player.Listener {
    override fun onEvents(player: Player, events: Player.Events) = delegate.onEvents(player, events)
    override fun onTimelineChanged(timeline: Timeline, reason: Int) = delegate.onTimelineChanged(timeline, reason)
    override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) = delegate.onMediaItemTransition(mediaItem, reason)
    override fun onTracksChanged(tracks: Tracks) = delegate.onTracksChanged(tracks)
    override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) = delegate.onMediaMetadataChanged(mediaMetadata)
    override fun onPlaylistMetadataChanged(mediaMetadata: MediaMetadata) = delegate.onPlaylistMetadataChanged(mediaMetadata)
    override fun onIsLoadingChanged(isLoading: Boolean) = delegate.onIsLoadingChanged(isLoading)
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onLoadingChanged(isLoading: Boolean) = delegate.onLoadingChanged(isLoading)
    override fun onAvailableCommandsChanged(availableCommands: Player.Commands) = delegate.onAvailableCommandsChanged(availableCommands)
    override fun onTrackSelectionParametersChanged(parameters: TrackSelectionParameters) = delegate.onTrackSelectionParametersChanged(parameters)
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onPlayerStateChanged(playWhenReady: Boolean, playbackState: Int) = delegate.onPlayerStateChanged(playWhenReady, playbackState)
    override fun onPlaybackStateChanged(playbackState: Int) = delegate.onPlaybackStateChanged(playbackState)
    override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = delegate.onPlayWhenReadyChanged(playWhenReady, reason)
    override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) = delegate.onPlaybackSuppressionReasonChanged(playbackSuppressionReason)
    override fun onIsPlayingChanged(isPlaying: Boolean) = delegate.onIsPlayingChanged(isPlaying)
    override fun onRepeatModeChanged(repeatMode: Int) = delegate.onRepeatModeChanged(repeatMode)
    override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) = delegate.onShuffleModeEnabledChanged(shuffleModeEnabled)
    override fun onPlayerError(error: PlaybackException) = delegate.onPlayerError(error)
    override fun onPlayerErrorChanged(error: PlaybackException?) = delegate.onPlayerErrorChanged(error)
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onPositionDiscontinuity(reason: Int) = delegate.onPositionDiscontinuity(reason)
    override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) =
        delegate.onPositionDiscontinuity(oldPosition, newPosition, reason)
    override fun onPlaybackParametersChanged(playbackParameters: PlaybackParameters) = delegate.onPlaybackParametersChanged(playbackParameters)
    override fun onSeekBackIncrementChanged(seekBackIncrementMs: Long) = delegate.onSeekBackIncrementChanged(seekBackIncrementMs)
    override fun onSeekForwardIncrementChanged(seekForwardIncrementMs: Long) = delegate.onSeekForwardIncrementChanged(seekForwardIncrementMs)
    override fun onMaxSeekToPreviousPositionChanged(maxSeekToPreviousPositionMs: Long) = delegate.onMaxSeekToPreviousPositionChanged(maxSeekToPreviousPositionMs)
    override fun onAudioSessionIdChanged(audioSessionId: Int) = delegate.onAudioSessionIdChanged(audioSessionId)
    override fun onAudioAttributesChanged(audioAttributes: AudioAttributes) = delegate.onAudioAttributesChanged(audioAttributes)
    override fun onVolumeChanged(volume: Float) = delegate.onVolumeChanged(volume)
    override fun onSkipSilenceEnabledChanged(skipSilenceEnabled: Boolean) = delegate.onSkipSilenceEnabledChanged(skipSilenceEnabled)
    override fun onDeviceInfoChanged(deviceInfo: DeviceInfo) = delegate.onDeviceInfoChanged(deviceInfo)
    override fun onDeviceVolumeChanged(volume: Int, muted: Boolean) = delegate.onDeviceVolumeChanged(volume, muted)
    override fun onVideoSizeChanged(videoSize: VideoSize) = delegate.onVideoSizeChanged(videoSize)
    override fun onSurfaceSizeChanged(width: Int, height: Int) = delegate.onSurfaceSizeChanged(width, height)
    override fun onRenderedFirstFrame() = delegate.onRenderedFirstFrame()
    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onCues(cues: MutableList<Cue>) = delegate.onCues(cues)
    override fun onCues(cueGroup: CueGroup) = delegate.onCues(cueGroup)
    override fun onMetadata(metadata: Metadata) = delegate.onMetadata(metadata)
}

@OptIn(UnstableApi::class)
internal open class SegmentedForwardingPlayer(
    private val exoPlayer: ExoPlayer,
    private val activeManifest: ActiveManifestHolder,
    private val sessions: SegmentedSessionRegistry,
    private val createMediaSource: (MediaItem) -> MediaSource,
    private val mainScope: CoroutineScope,
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.IO,
    private val onMetadataUpdated: ((MediaMetadata) -> Unit)? = null,
) : ForwardingPlayer(exoPlayer) {
    private val listeners = CopyOnWriteArrayList<Player.Listener>()
    private val wrappers = ConcurrentHashMap<Player.Listener, Player.Listener>()
    private var seekJob: Job? = null
    private var verifyJob: Job? = null
    private var verifyingEnd: Boolean = false
    private var verifiedEndMs: Long? = null
    private var pendingSeekTargetMs: Long? = null
    private var reselectDepth: Int = 0
    private var syntheticError: PlaybackException? = null
    private var currentManifestUrl: String? =
        exoPlayer.currentMediaItem?.localConfiguration?.uri?.toString() ?: activeManifest.url

    private inner class InterceptingListener(
        delegate: Player.Listener,
    ) : DelegatingPlayerListener(delegate) {
        override fun onPlaybackStateChanged(playbackState: Int) {
            if (pendingSeekTargetMs != null &&
                (playbackState == Player.STATE_READY || playbackState == Player.STATE_ENDED)
            ) {
                return
            }
            if (playbackState == Player.STATE_READY) {
                val session = activeSession()
                val reselectTarget = session?.consumePreCommitReselect()
                if (reselectTarget != null && reselectDepth < (session.currentTimeline()?.count ?: 1)) {
                    handleSegmentedSeek(reselectTarget, reselectDepth + 1)
                    return
                }
                session?.markCommitted()
                reselectDepth = 0
            }
            if (playbackState == Player.STATE_ENDED && handleSegmentedEnded()) return
            delegate.onPlaybackStateChanged(playbackState)
        }

        override fun onPlayerError(error: PlaybackException) {
            val session = activeSession()
            val enriched = enrichPlaybackException(error, session?.peekFailure(), segmented = session != null)
            syntheticError = enriched
            delegate.onPlayerError(enriched)
        }

        override fun onPlayerErrorChanged(error: PlaybackException?) {
            val session = activeSession()
            val enriched = error?.let { enrichPlaybackException(it, session?.peekFailure(), segmented = session != null) }
            syntheticError = enriched
            delegate.onPlayerErrorChanged(enriched)
        }

        override fun onEvents(player: Player, events: Player.Events) {
            if (pendingSeekTargetMs != null) return
            if (verifyingEnd && exoPlayer.playbackState == Player.STATE_ENDED) return
            delegate.onEvents(this@SegmentedForwardingPlayer, events)
        }
    }

    private fun activeSession(): SegmentedStreamSession? {
        val url = exoPlayer.currentMediaItem?.localConfiguration?.uri?.toString()
            ?: currentManifestUrl
            ?: activeManifest.url
        return sessions.getIfPresent(url)
    }

    private fun resetOverlayState(cancelJobs: Boolean = true) {
        if (cancelJobs) {
            seekJob?.cancel()
            seekJob = null
            verifyJob?.cancel()
            verifyJob = null
        }
        verifyingEnd = false
        verifiedEndMs = null
        pendingSeekTargetMs = null
        reselectDepth = 0
        syntheticError = null
    }

    fun cancelPendingOperations() {
        activeSession()?.setPreCommitReselectListener(null)
        resetOverlayState(cancelJobs = true)
    }

    fun adoptCommittedSession(url: String, session: SegmentedStreamSession) {
        currentManifestUrl = url
        activeManifest.url = url
        resetOverlayState(cancelJobs = true)
        session.markCommitted()
        bindPreCommitReselect(url, session)
    }

    private fun bindPreCommitReselect(url: String, session: SegmentedStreamSession) {
        session.setPreCommitReselectListener { gen, originalTargetMs ->
            mainScope.launch {
                if (currentManifestUrl != url || !session.isCurrentSeek(gen)) return@launch
                val limit = session.currentTimeline()?.count ?: 1
                if (reselectDepth < limit && session.consumePreCommitReselect() != null) {
                    handleSegmentedSeek(originalTargetMs, reselectDepth + 1)
                }
            }
        }
    }

    private fun trackMediaItem(item: MediaItem?) {
        val url = item?.localConfiguration?.uri?.toString()
        val prev = currentManifestUrl
        if (prev != null && prev != url) {
            sessions.getIfPresent(prev)?.setPreCommitReselectListener(null)
            sessions.remove(prev)
        }
        currentManifestUrl = url
        activeManifest.url = url
        resetOverlayState(cancelJobs = true)
        if (url != null && isStreamRoute(url)) {
            val session = sessions.getOrCreate(url)
            session.beginInitialRun()
            bindPreCommitReselect(url, session)
        }
    }

    private fun handleSegmentedEnded(): Boolean {
        val url = exoPlayer.currentMediaItem?.localConfiguration?.uri?.toString() ?: return false
        if (!isStreamRoute(url)) return false
        val session = sessions.getIfPresent(url) ?: return false
        if (verifiedEndMs != null) return false
        if (syntheticError != null) return true
        if (verifyingEnd) return true

        val snap = session.snapshot()
        val playedMs = exoPlayer.currentPosition.coerceAtLeast(0L)
        val highWater = session.recordObservedPosition(playedMs)
        verifyingEnd = true
        verifyJob?.cancel()
        verifyJob = mainScope.launch {
            try {
                val finalDurationMs = withContext(ioDispatcher) {
                    verifySegmentedTerminal(session, playedMs)
                }
                if (currentManifestUrl != url || session.snapshot().runGeneration != snap.runGeneration) return@launch
                verifyingEnd = false
                // 提交后回填若缩短总时长，终态进度不倒跳回小于已播放高水位的位置。
                verifiedEndMs = maxOf(finalDurationMs, highWater)
                listeners.forEach { it.onPlaybackStateChanged(Player.STATE_ENDED) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: StreamResourceException) {
                if (currentManifestUrl != url || session.snapshot().runGeneration != snap.runGeneration) return@launch
                verifyingEnd = false
                session.recordFailure(e)
                val playbackEx = toPlaybackException(e)
                syntheticError = playbackEx
                listeners.forEach {
                    it.onPlayerErrorChanged(playbackEx)
                    it.onPlayerError(playbackEx)
                }
            }
        }
        return true
    }

    override fun addListener(listener: Player.Listener) {
        listeners.addIfAbsent(listener)
        val wrapped = wrappers.computeIfAbsent(listener) { InterceptingListener(it) }
        super.addListener(wrapped)
    }

    override fun removeListener(listener: Player.Listener) {
        listeners.remove(listener)
        val wrapped = wrappers.remove(listener) ?: listener
        super.removeListener(wrapped)
    }

    fun notifyMetadataChanged(metadata: MediaMetadata) {
        listeners.forEach { l -> runCatching { l.onMediaMetadataChanged(metadata) } }
        onMetadataUpdated?.invoke(metadata)
    }

    override fun setMediaItem(mediaItem: MediaItem) {
        trackMediaItem(mediaItem)
        super.setMediaItem(mediaItem)
    }

    override fun setMediaItem(mediaItem: MediaItem, startPositionMs: Long) {
        trackMediaItem(mediaItem)
        super.setMediaItem(mediaItem, startPositionMs)
    }

    override fun setMediaItem(mediaItem: MediaItem, resetPosition: Boolean) {
        trackMediaItem(mediaItem)
        super.setMediaItem(mediaItem, resetPosition)
    }

    override fun setMediaItems(mediaItems: MutableList<MediaItem>) {
        trackMediaItem(mediaItems.firstOrNull())
        super.setMediaItems(mediaItems)
    }

    override fun setMediaItems(mediaItems: MutableList<MediaItem>, resetPosition: Boolean) {
        trackMediaItem(mediaItems.firstOrNull())
        super.setMediaItems(mediaItems, resetPosition)
    }

    override fun setMediaItems(mediaItems: MutableList<MediaItem>, startIndex: Int, startPositionMs: Long) {
        trackMediaItem(mediaItems.getOrNull(startIndex))
        super.setMediaItems(mediaItems, startIndex, startPositionMs)
    }

    override fun stop() {
        resetOverlayState(cancelJobs = true)
        super.stop()
    }

    override fun clearMediaItems() {
        trackMediaItem(null)
        super.clearMediaItems()
    }

    override fun release() {
        trackMediaItem(null)
        super.release()
    }

    override fun getPlaybackState(): Int = when {
        pendingSeekTargetMs != null -> Player.STATE_BUFFERING
        verifyingEnd && super.getPlaybackState() == Player.STATE_ENDED -> Player.STATE_BUFFERING
        else -> super.getPlaybackState()
    }

    override fun getDuration(): Long {
        val base = activeSession()?.effectiveDurationMs()?.takeIf { it > 0L } ?: super.getDuration()
        if (base <= 0L || pendingSeekTargetMs != null) return base
        return maxOf(base, currentPosition.coerceAtLeast(0L))
    }

    override fun getCurrentPosition(): Long {
        verifiedEndMs?.let { return it }
        pendingSeekTargetMs?.let { return it }
        val raw = super.getCurrentPosition().coerceAtLeast(0L)
        return activeSession()?.recordObservedPosition(raw) ?: raw
    }

    override fun getPlayerError(): PlaybackException? {
        syntheticError?.let { return it }
        val session = activeSession()
        return super.getPlayerError()?.let { enrichPlaybackException(it, session?.peekFailure(), segmented = session != null) }
    }

    private fun handleSegmentedSeek(positionMs: Long, depth: Int = 0): Boolean {
        val item = exoPlayer.currentMediaItem ?: return false
        val url = item.localConfiguration?.uri?.toString() ?: return false
        if (positionMs < 0L || !isStreamRoute(url) || !streamResourceAllowed(url, url)) return false
        currentManifestUrl = url
        activeManifest.url = url
        val session = sessions.getOrCreate(url)
        bindPreCommitReselect(url, session)
        val existingTimeline = session.currentTimeline()
        // 无 #CODA-REMEASURE:1 的旧端/旧素材：保留原有 Media3 定位行为，不刷新清单也不探测分片。
        if (existingTimeline != null && !existingTimeline.remeasures) return false

        resetOverlayState(cancelJobs = true)
        reselectDepth = depth
        val gen = session.nextSeekGeneration()
        pendingSeekTargetMs = positionMs
        val resume = exoPlayer.playWhenReady
        listeners.forEach { it.onPlaybackStateChanged(Player.STATE_BUFFERING) }
        seekJob = mainScope.launch {
            try {
                val initialTimeline = existingTimeline ?: withContext(ioDispatcher) {
                    fetchParsedManifest(url, PlaybackStage.Init).also { session.onManifestLoaded(it) }
                }
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url) return@launch
                if (!initialTimeline.remeasures) {
                    pendingSeekTargetMs = null
                    exoPlayer.seekTo(positionMs)
                    return@launch
                }
                val rateHz = session.currentSampleRateHz()
                    ?: exoPlayer.audioFormat?.sampleRate?.takeIf { it > 0 }
                    ?: withContext(ioDispatcher) { loadInitSampleRate(url) }?.also { session.onInitSampleRate(it) }
                    ?: DEFAULT_SEGMENT_SAMPLE_RATE_HZ
                val resolved = withContext(ioDispatcher) {
                    resolveSegmentedSeek(
                        manifestUrl = url,
                        initialTimeline = initialTimeline,
                        sampleRateHz = rateHz,
                        targetMs = positionMs,
                    )
                }
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url) return@launch
                if (!session.applySeekResult(gen, resolved, positionMs)) return@launch
                pendingSeekTargetMs = null
                exoPlayer.setMediaSource(createMediaSource(item), resolved.targetMs)
                exoPlayer.prepare()
                exoPlayer.playWhenReady = resume
            } catch (e: CancellationException) {
                throw e
            } catch (e: StreamResourceException) {
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url) return@launch
                pendingSeekTargetMs = null
                session.recordFailure(e)
                exoPlayer.stop()
                val playbackEx = toPlaybackException(e)
                syntheticError = playbackEx
                listeners.forEach {
                    it.onPlayerErrorChanged(playbackEx)
                    it.onPlayerError(playbackEx)
                }
            }
        }
        return true
    }

    override fun seekTo(positionMs: Long) {
        if (!handleSegmentedSeek(positionMs)) super.seekTo(positionMs)
    }

    override fun seekTo(mediaItemIndex: Int, positionMs: Long) {
        if (mediaItemIndex != currentMediaItemIndex || !handleSegmentedSeek(positionMs)) {
            super.seekTo(mediaItemIndex, positionMs)
        }
    }
}
