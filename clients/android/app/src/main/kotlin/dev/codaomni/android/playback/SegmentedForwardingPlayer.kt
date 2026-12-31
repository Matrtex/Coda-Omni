// Android Media3 分段转发播放器：负责在播跳播静默止旧、最新意图锁定、提交前重选与终态核验。
package dev.codaomni.android.playback

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.FlagSet
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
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
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList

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
    private var seekResumeIntent: Boolean? = null
    private var advertisedPlayWhenReady: Boolean? = null
    private var reselectDepth: Int = 0
    private var syntheticError: PlaybackException? = null
    private var currentManifestUrl: String? =
        exoPlayer.currentMediaItem?.localConfiguration?.uri?.toString() ?: activeManifest.url

    // 独立内部监听：确保定位等待期间无论外部监听器数量，失焦或系统暂停都立刻清除待恢复意图并保持广播一致。
    private val internalExoListener = object : Player.Listener {
        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (pendingSeekTargetMs != null && !playWhenReady) {
                seekResumeIntent = false
                advertisedPlayWhenReady = null
            }
        }

        override fun onPlaybackSuppressionReasonChanged(playbackSuppressionReason: Int) {
            if (pendingSeekTargetMs != null &&
                playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE
            ) {
                val hadAdvertisedTrue = advertisedPlayWhenReady == true
                seekResumeIntent = false
                advertisedPlayWhenReady = null
                emitPlayWhenReadyFallbackIfNeeded(
                    wasExoPlayWhenReady = exoPlayer.playWhenReady,
                    hadAdvertisedTrue = hadAdvertisedTrue,
                    reason = Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS,
                )
            }
        }

        override fun onTracksChanged(tracks: Tracks) {
            val audioMime = tracks.groups.firstOrNull { it.type == C.TRACK_TYPE_AUDIO && it.isSelected }
                ?.let { group ->
                    (0 until group.length).firstOrNull { group.isTrackSelected(it) }
                        ?.let { group.getTrackFormat(it).sampleMimeType }
                }
            activeSession()?.onAudioInputMimeType(audioMime)
        }
    }

    private fun emitSyntheticEvents(vararg eventFlags: Int) {
        if (eventFlags.isEmpty()) return
        val events = Player.Events(FlagSet.Builder().addAll(*eventFlags).build())
        listeners.forEach { it.onEvents(this, events) }
    }

    private fun emitPlayWhenReadyFallbackIfNeeded(
        wasExoPlayWhenReady: Boolean,
        hadAdvertisedTrue: Boolean,
        reason: Int,
    ) {
        if (!wasExoPlayWhenReady && hadAdvertisedTrue) {
            listeners.forEach { it.onPlayWhenReadyChanged(false, reason) }
            emitSyntheticEvents(Player.EVENT_PLAY_WHEN_READY_CHANGED)
        }
    }

    init {
        exoPlayer.addListener(internalExoListener)
    }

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

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (pendingSeekTargetMs != null && isPlaying) return
            delegate.onIsPlayingChanged(isPlaying)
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

    private fun armQuiesceReleaseForTransition() {
        if (activeManifest.seekQuiesced.get()) {
            activeManifest.clearQuiesceOnNextFlush.set(true)
        }
    }

    private fun clearQuiesceImmediately() {
        activeManifest.resumeSinkAfterQuiesceFlush.set(false)
        activeManifest.clearQuiesceOnNextFlush.set(false)
        activeManifest.seekQuiesced.set(false)
    }

    private fun resetOverlayState(
        cancelJobs: Boolean = true,
        preserveSeekIntent: Boolean = false,
        releaseQuiesceOnFlush: Boolean = false,
    ) {
        if (cancelJobs) {
            seekJob?.cancel()
            seekJob = null
            verifyJob?.cancel()
            verifyJob = null
        }
        verifyingEnd = false
        verifiedEndMs = null
        pendingSeekTargetMs = null
        if (!preserveSeekIntent) {
            seekResumeIntent = null
            advertisedPlayWhenReady = null
            if (releaseQuiesceOnFlush) armQuiesceReleaseForTransition() else clearQuiesceImmediately()
        }
        reselectDepth = 0
        syntheticError = null
    }

    fun cancelPendingOperations() {
        activeSession()?.setPreCommitReselectListener(null)
        activeSession()?.nextSeekGeneration()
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
            sessions.getIfPresent(prev)?.let {
                it.setPreCommitReselectListener(null)
                it.nextSeekGeneration()
            }
            sessions.remove(prev)
        }
        currentManifestUrl = url
        activeManifest.url = url
        resetOverlayState(cancelJobs = true, releaseQuiesceOnFlush = url != null)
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
                emitSyntheticEvents(Player.EVENT_PLAYBACK_STATE_CHANGED)
            } catch (e: CancellationException) {
                throw e
            } catch (e: StreamResourceException) {
                if (currentManifestUrl != url || session.snapshot().runGeneration != snap.runGeneration) return@launch
                verifyingEnd = false
                session.recordFailure(e)
                exoPlayer.playWhenReady = false
                exoPlayer.stop()
                val playbackEx = toPlaybackException(e)
                syntheticError = playbackEx
                listeners.forEach {
                    it.onPlayerErrorChanged(playbackEx)
                    it.onPlayerError(playbackEx)
                }
                emitSyntheticEvents(Player.EVENT_PLAYER_ERROR, Player.EVENT_PLAYBACK_STATE_CHANGED)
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

    override fun play() {
        setPlayWhenReady(true)
    }

    override fun pause() {
        setPlayWhenReady(false)
    }

    override fun setPlayWhenReady(playWhenReady: Boolean) {
        if (pendingSeekTargetMs != null) {
            if (!playWhenReady) {
                val hadAdvertisedTrue = advertisedPlayWhenReady == true
                val wasExoPlayWhenReady = exoPlayer.playWhenReady
                seekResumeIntent = false
                advertisedPlayWhenReady = null
                super.setPlayWhenReady(false)
                emitPlayWhenReadyFallbackIfNeeded(
                    wasExoPlayWhenReady = wasExoPlayWhenReady,
                    hadAdvertisedTrue = hadAdvertisedTrue,
                    reason = Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST,
                )
            } else if (exoPlayer.playbackSuppressionReason != Player.PLAYBACK_SUPPRESSION_REASON_NONE) {
                val hadAdvertisedTrue = advertisedPlayWhenReady == true
                seekResumeIntent = false
                advertisedPlayWhenReady = null
                emitPlayWhenReadyFallbackIfNeeded(
                    wasExoPlayWhenReady = exoPlayer.playWhenReady,
                    hadAdvertisedTrue = hadAdvertisedTrue,
                    reason = Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS,
                )
            } else {
                val prev = seekResumeIntent
                seekResumeIntent = true
                if (prev != true) {
                    advertisedPlayWhenReady = true
                    listeners.forEach {
                        it.onPlayWhenReadyChanged(true, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                    }
                    emitSyntheticEvents(Player.EVENT_PLAY_WHEN_READY_CHANGED)
                }
            }
            return
        }
        super.setPlayWhenReady(playWhenReady)
    }

    override fun getPlayWhenReady(): Boolean = seekResumeIntent ?: super.getPlayWhenReady()

    override fun isPlaying(): Boolean = if (pendingSeekTargetMs != null) false else super.isPlaying()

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
        activeSession()?.nextSeekGeneration()
        resetOverlayState(cancelJobs = true, releaseQuiesceOnFlush = true)
        super.stop()
    }

    override fun clearMediaItems() {
        trackMediaItem(null)
        super.clearMediaItems()
    }

    override fun release() {
        exoPlayer.removeListener(internalExoListener)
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
        if ((exoPlayer.playbackState == Player.STATE_IDLE || syntheticError != null) && pendingSeekTargetMs == null) return true
        currentManifestUrl = url
        activeManifest.url = url
        val session = sessions.getOrCreate(url)
        bindPreCommitReselect(url, session)
        val existingTimeline = session.currentTimeline()
        // 无 #CODA-REMEASURE:1 的旧端/旧素材：保留原有 Media3 定位行为，不刷新清单也不探测分片，但必须同步重置会话基线。
        if (existingTimeline != null && !existingTimeline.remeasures) {
            resetOverlayState(cancelJobs = true)
            val rateHz = session.currentSampleRateHz()
                ?: exoPlayer.audioFormat?.sampleRate?.takeIf { it > 0 }
                ?: DEFAULT_SEGMENT_SAMPLE_RATE_HZ
            session.applyLegacySeekPosition(positionMs, existingTimeline, rateHz)
            return false
        }

        val alreadySeeking = pendingSeekTargetMs != null
        val wasPlaying = !alreadySeeking && exoPlayer.isPlaying
        val lockedIntent = if (alreadySeeking) {
            seekResumeIntent == true
        } else {
            exoPlayer.playWhenReady && exoPlayer.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE
        }
        resetOverlayState(cancelJobs = true, preserveSeekIntent = true)
        seekResumeIntent = lockedIntent
        reselectDepth = depth
        val gen = session.nextSeekGeneration()
        pendingSeekTargetMs = positionMs
        activeManifest.clearQuiesceOnNextFlush.set(false)
        activeManifest.seekQuiesced.set(true)
        if (!alreadySeeking) {
            listeners.forEach {
                if (wasPlaying) it.onIsPlayingChanged(false)
                it.onPlaybackStateChanged(Player.STATE_BUFFERING)
            }
        }
        seekJob = mainScope.launch {
            try {
                val initialTimeline = existingTimeline ?: withContext(ioDispatcher) {
                    fetchParsedManifest(url, PlaybackStage.Init).also { session.onManifestLoaded(it) }
                }
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url || pendingSeekTargetMs == null) return@launch
                if (!initialTimeline.remeasures) {
                    val rateHz = session.currentSampleRateHz()
                        ?: exoPlayer.audioFormat?.sampleRate?.takeIf { it > 0 }
                        ?: withContext(ioDispatcher) { loadInitAudioInfo(url) }?.also { session.onInitAudioInfo(it) }?.sampleRateHz
                        ?: DEFAULT_SEGMENT_SAMPLE_RATE_HZ
                    if (!session.isCurrentSeek(gen) || currentManifestUrl != url || pendingSeekTargetMs == null) return@launch
                    session.applyLegacySeekPosition(positionMs, initialTimeline, rateHz)
                    val shouldResume = seekResumeIntent == true &&
                        exoPlayer.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE
                    val hadAdvertisedTrue = advertisedPlayWhenReady == true
                    val wasExoPlayWhenReady = exoPlayer.playWhenReady
                    pendingSeekTargetMs = null
                    seekResumeIntent = null
                    advertisedPlayWhenReady = null
                    activeManifest.resumeSinkAfterQuiesceFlush.set(shouldResume)
                    armQuiesceReleaseForTransition()
                    exoPlayer.playWhenReady = shouldResume
                    if (!shouldResume) {
                        emitPlayWhenReadyFallbackIfNeeded(
                            wasExoPlayWhenReady = wasExoPlayWhenReady,
                            hadAdvertisedTrue = hadAdvertisedTrue,
                            reason = Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS,
                        )
                    }
                    exoPlayer.seekTo(positionMs)
                    return@launch
                }
                val rateHz = session.currentSampleRateHz()
                    ?: exoPlayer.audioFormat?.sampleRate?.takeIf { it > 0 }
                    ?: withContext(ioDispatcher) { loadInitAudioInfo(url) }?.also { session.onInitAudioInfo(it) }?.sampleRateHz
                    ?: DEFAULT_SEGMENT_SAMPLE_RATE_HZ
                val resolved = withContext(ioDispatcher) {
                    resolveSegmentedSeek(
                        manifestUrl = url,
                        initialTimeline = initialTimeline,
                        sampleRateHz = rateHz,
                        targetMs = positionMs,
                    )
                }
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url || pendingSeekTargetMs == null) return@launch
                if (!session.applySeekResult(gen, resolved, positionMs)) return@launch
                val shouldResume = seekResumeIntent == true &&
                    exoPlayer.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE
                val hadAdvertisedTrue = advertisedPlayWhenReady == true
                val wasExoPlayWhenReady = exoPlayer.playWhenReady
                pendingSeekTargetMs = null
                seekResumeIntent = null
                advertisedPlayWhenReady = null
                armQuiesceReleaseForTransition()
                exoPlayer.playWhenReady = shouldResume
                if (!shouldResume) {
                    emitPlayWhenReadyFallbackIfNeeded(
                        wasExoPlayWhenReady = wasExoPlayWhenReady,
                        hadAdvertisedTrue = hadAdvertisedTrue,
                        reason = Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS,
                    )
                }
                exoPlayer.setMediaSource(createMediaSource(item), resolved.targetMs)
                exoPlayer.prepare()
            } catch (e: CancellationException) {
                throw e
            } catch (e: StreamResourceException) {
                if (!session.isCurrentSeek(gen) || currentManifestUrl != url) return@launch
                val hadAdvertisedTrue = advertisedPlayWhenReady == true
                val wasExoPlayWhenReady = exoPlayer.playWhenReady
                pendingSeekTargetMs = null
                seekResumeIntent = null
                advertisedPlayWhenReady = null
                armQuiesceReleaseForTransition()
                session.recordFailure(e)
                exoPlayer.playWhenReady = false
                emitPlayWhenReadyFallbackIfNeeded(
                    wasExoPlayWhenReady = wasExoPlayWhenReady,
                    hadAdvertisedTrue = hadAdvertisedTrue,
                    reason = Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST,
                )
                exoPlayer.stop()
                val playbackEx = toPlaybackException(e)
                syntheticError = playbackEx
                listeners.forEach {
                    it.onPlayerErrorChanged(playbackEx)
                    it.onPlayerError(playbackEx)
                }
                emitSyntheticEvents(Player.EVENT_PLAYER_ERROR, Player.EVENT_PLAYBACK_STATE_CHANGED)
            }
        }
        return true
    }

    private fun syncCurrentPositionToListeners() {
        val pos = currentPosition.coerceAtLeast(0L)
        val info = Player.PositionInfo(
            null,
            currentMediaItemIndex,
            currentMediaItem,
            null,
            currentPeriodIndex,
            pos,
            pos,
            C.INDEX_UNSET,
            C.INDEX_UNSET,
        )
        listeners.forEach { it.onPositionDiscontinuity(info, info, Player.DISCONTINUITY_REASON_INTERNAL) }
    }

    override fun seekTo(positionMs: Long) {
        if (positionMs < 0L && positionMs != C.TIME_UNSET) {
            syncCurrentPositionToListeners()
            return
        }
        if (!handleSegmentedSeek(positionMs)) super.seekTo(positionMs)
    }

    override fun seekTo(mediaItemIndex: Int, positionMs: Long) {
        if (positionMs < 0L && positionMs != C.TIME_UNSET) {
            syncCurrentPositionToListeners()
            return
        }
        if (mediaItemIndex != currentMediaItemIndex || !handleSegmentedSeek(positionMs)) {
            super.seekTo(mediaItemIndex, positionMs)
        }
    }
}
