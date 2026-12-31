// Android 原生播放状态协调器：统一托管 Media3 Controller、音频流请求头透传、持久化偏好、队列增删、音质无缝切换与逐字歌词。

package dev.codaomni.android.playback

import android.net.Uri
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.media3.common.Player
import androidx.compose.ui.graphics.asImageBitmap
import androidx.media3.session.MediaController
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricPayload
import dev.codaomni.shared.LyricStatus
import dev.codaomni.shared.QualityTierOption
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.postComment
import dev.codaomni.shared.TrackQualitiesModel
import dev.codaomni.shared.isStreamRoute
import dev.codaomni.shared.playingQuality
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Stable
class PlaybackCoordinator(
    private val bridge: BridgeApiClient,
    private val scope: CoroutineScope,
    private val localStore: AndroidLocalStore? = null,
    private val localLyrics: (String) -> LyricPayload = { LyricPayload() },
) {
    private val queue = QueueController(waitForPlayback = true)
    private val autoSkip = AutoSkip(scope, { queue.canAutoSkip }, ::showToast, { playNext(manual = false) })
    var catalogVersion by mutableLongStateOf(bridge.playbackGeneration.value)
        private set
    private val requests = TrackRequests(scope)
    private var trackRequestGen = 0L
    private var qualityJob: Job? = null
    private var artworkBytes: ByteArray? = null
    private val timing = PlaybackTiming(scope, localStore, ::showToast) { activePlayer?.pause() }
    private var currentAudioUrl: String? = null
        set(value) { if (field != value) bridge.releaseStream(field); field = value }

    internal suspend fun prefetchNext() {
        delay(750L)
        if (!isPlaying || isResolvingTrack) return
        val next = queue.peekNext() ?: return
        bridge.prefetchTrack(next, localStore?.loadPreferredQuality(next.sourceId).orEmpty())
    }

    var mediaController by mutableStateOf<MediaController?>(null)
        internal set
    internal var boundPlayer by mutableStateOf<Player?>(null)
    private val activePlayer: Player? get() = boundPlayer ?: mediaController
    internal var controllerProvider: (suspend () -> MediaController?)? = null
    var currentSong by mutableStateOf<SongModel?>(null); private set
    var isResolvingTrack by mutableStateOf(false); private set
    var currentQueueIndex by mutableIntStateOf(-1); private set
    var allQueueTracks by mutableStateOf<List<SongModel>>(emptyList()); private set
    var activePlaylistKey by mutableStateOf<String?>(null); private set
    var currentArtwork by mutableStateOf<ImageBitmap?>(null); private set
    var fluidColors by mutableStateOf(FluidColors.seeded("Coda-Omni")); private set
    var isPlaying by mutableStateOf(false); internal set
    var positionMs by mutableLongStateOf(0L); internal set
    var durationMs by mutableLongStateOf(0L); internal set
    private var resolvedQualityId by mutableStateOf("")
    private var currentActualQualityId by mutableStateOf("")
    private var resolvedQualityLabel by mutableStateOf("")
    private var qualityInfo by mutableStateOf<TrackQualitiesModel?>(null)
    private val playingQuality by derivedStateOf {
        qualityInfo?.playingQuality(resolvedQualityId, resolvedQualityLabel, currentActualQualityId)
    }
    val currentQualityId get() = playingQuality?.id ?: resolvedQualityId
    val qualityLabel: String get() = playingQuality?.label ?: resolvedQualityLabel
    val availableQualities: List<QualityTierOption>
        get() = if (isResolvingTrack) emptyList() else playingQuality?.menu.orEmpty()
    var qualitySourceName by mutableStateOf(""); private set
    var lyrics by mutableStateOf<List<LyricLineModel>>(emptyList()); private set
    var lyricStatus by mutableStateOf(LyricStatus.EMPTY); private set
    internal val commentFeed = TrackComments(
        scope, requests, { bridge.commentSession }, bridge::fetchCommentPage,
        publish = { song, text, session -> bridge.postComment(song, text, expectedSession = session) },
    )
    var lyricOffsetMs by mutableLongStateOf(0L); private set
    var loopMode by mutableStateOf(LoopMode.REPEAT_ALL); private set
    val sleepMinutesLeft get() = timing.sleepMinutesLeft
    var toastMessage by mutableStateOf<String?>(null); private set
    var toastId by mutableIntStateOf(0); private set

    val records get() = timing.records

    fun showToast(msg: String) {
        val clean = msg.trim()
        if (clean.isEmpty()) return
        toastMessage = clean
        toastId += 1
    }

    fun loopModeLabel(): String = when (loopMode) {
        LoopMode.REPEAT_ALL -> "列表循环"
        LoopMode.SHUFFLE -> "随机播放"
        LoopMode.REPEAT_ONE -> "单曲循环"
        LoopMode.SEQUENCE -> "顺序播放"
    }

    fun flushListeningRecord() = timing.flushListeningRecord(currentSong)

    var queueRevision = 0L
        private set

    fun appendPage(songs: List<SongModel>) {
        if (songs.isEmpty()) return
        if (queue.allTracks.isEmpty()) return playSongList(songs, 0)
        queue.appendPage(songs)
        syncQueueSnapshot()
    }

    fun playSongList(songs: List<SongModel>, startIndex: Int, playlistKey: String? = null) {
        if (songs.isEmpty()) {
            showToast("当前列表暂无可播放曲目")
            return
        }
        flushListeningRecord()
        queueRevision++
        if (songs == queue.allTracks && startIndex in songs.indices) queue.selectIndex(startIndex)
        else queue.setQueue(songs, startIndex)
        syncQueueSnapshot()
        activePlaylistKey = playlistKey
        val song = queue.currentSong ?: return
        startTrackInternal(song)
    }

    private fun startTrackInternal(song: SongModel, manual: Boolean = true) {
        SegmentTiming.begin()
        cancelSkip(manual)
        PlayedAudioCache.cancel()
        currentSong = song
        currentQueueIndex = queue.currentIndex
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        lyricStatus = LyricStatus.LOADING
        commentFeed.reset(song)
        timing.sessionStartedMs = 0L
        OemPlaybackBridge.isTransitioningTrack = true
        activePlayer?.stop()
        isPlaying = false
        OemPlaybackBridge.lastPlayedItem = null
        OemPlaybackBridge.currentAudioHeaders = emptyMap()
        OemPlaybackBridge.currentTrackMeta = OemTrackMetaSnapshot(
            mediaId = song.songKey,
            title = song.title,
            artist = song.artistText,
            album = song.albumName.ifBlank { song.artistText },
            durationMs = song.durationMs,
            coverUrl = song.coverUrl,
        )

        qualityJob?.cancel()
        artworkBytes = null
        currentArtwork = ArtworkCache.preview(song.coverUrl, song.coverReferer)?.asImageBitmap()
        currentAudioUrl = null
        qualityInfo = null
        resolvedQualityId = ""
        currentActualQualityId = ""
        resolvedQualityLabel = "加载中…"
        qualitySourceName = ""
        isResolvingTrack = true
        val gen = ++trackRequestGen
        requests.start(
            local = !song.localUri.isNullOrBlank(),
            submit = {
                val started = System.nanoTime()
                try {
                    submitTrack(song, gen).also {
                        currentCoroutineContext().ensureActive()
                        if (!it && gen == trackRequestGen) trackUnavailable()
                    }
                } catch (e: CancellationException) {
                    currentCoroutineContext().ensureActive()
                    if (gen == trackRequestGen) resolvedQualityLabel = "播放请求已取消"
                    false
                } catch (_: Exception) {
                    currentCoroutineContext().ensureActive()
                    if (gen == trackRequestGen) {
                        LocalDiagnostics.record(DiagnosticEvent.REQUEST_ERROR, bridge.remoteBridgeOnline, started)
                        trackUnavailable()
                        failPlayback("加载歌曲失败，请稍后重试")
                    }
                    false
                }
            },
            onResolved = {
                if (gen == trackRequestGen) {
                    isResolvingTrack = false
                    OemPlaybackBridge.isTransitioningTrack = false
                }
            },
            artwork = { loadArtwork(song, gen) },
            lyrics = { loadLyrics(song, gen) },
            loadComments = commentFeed::load,
            onReady = commentFeed::submitted,
        )
    }

    private suspend fun submitTrack(song: SongModel, gen: Long): Boolean {
        val started = System.nanoTime()
        val remote = bridge.remoteBridgeOnline
        val epoch = PlayedAudioCache.epoch
        val version = bridge.playbackGeneration.value
        val local = song.localUri?.takeIf { it.isNotBlank() }
        var candidate: String? = null
        try {
            val resolved = if (local == null) {
                val result = bridge.resolveAudioFull(
                    song = song,
                    quality = localStore?.loadPreferredQuality(song.sourceId).orEmpty(),
                    allowQualityDowngrade = true,
                    allowCrossSourceFallback = false,
                )
                candidate = result?.url
                currentCoroutineContext().ensureActive()
                if (gen != trackRequestGen || version != bridge.playbackGeneration.value) return false
                if (result == null || result.unavailable || result.url.isBlank()) {
                    LocalDiagnostics.record(DiagnosticEvent.UNAVAILABLE, remote, started)
                    failPlayback(result?.unavailableMessage ?: "当前原平台暂不可播放该曲目")
                    return false
                }
                LocalDiagnostics.record(if (result.isTrial) DiagnosticEvent.TRIAL else DiagnosticEvent.RESOLVE, remote, started)
                result
            } else null
            val ctrl = ensurePlayer()
            currentCoroutineContext().ensureActive()
            if (gen != trackRequestGen || (local == null && version != bridge.playbackGeneration.value)) return false
            if (ctrl == null) {
                failPlayback("播放器连接失败，请稍后重试")
                return false
            }
            val url = local ?: requireNotNull(resolved).url
            if (local == null && (epoch != PlayedAudioCache.epoch || remote != bridge.remoteBridgeOnline)) return false
            val token = resolved?.let { cacheToken(remote, epoch, song, it) }
            val item = buildMediaItem(song, Uri.parse(url), artworkBytes, resolved?.mimeType, token, requestGen = gen)
            OemPlaybackBridge.currentAudioHeaders = resolved?.headers.orEmpty()
            resolvedQualityLabel = resolved?.qualityLabel ?: "本地原声"
            resolvedQualityId = resolved?.qualityId.orEmpty()
            currentActualQualityId = resolved?.actualQualityId.orEmpty()
            qualityInfo = resolved?.catalog
            qualitySourceName = resolved?.sourceName.orEmpty()
            currentAudioUrl = url
            if (resolved?.isTrial == true) showToast("当前曲目仅支持原平台试听片段")
            OemPlaybackBridge.lastPlayedItem = item
            ctrl.setMediaItem(item)
            ctrl.prepare()
            ctrl.play()
            timing.sessionStartedMs = System.currentTimeMillis()
            return true
        } finally {
            if (candidate != currentAudioUrl) bridge.releaseStream(candidate)
        }
    }

    private fun cacheToken(remote: Boolean, epoch: String, song: SongModel, audio: dev.codaomni.shared.ResolvedAudioModel): String? {
        val key = audioKey(if (remote) bridge.baseUrl else "direct", epoch, song, audio)
        return PlayedAudioCache.register(key, audio.url)
    }

    private inline fun <T> tryOrNull(block: () -> T): T? =
        try { block() } catch (e: CancellationException) { throw e } catch (_: Exception) { null }

    private suspend fun loadArtwork(song: SongModel, gen: Long) {
        val owner = currentCoroutineContext()
        val preview: ((android.graphics.Bitmap) -> Unit)? = if (currentArtwork != null) null else { thumb ->
            scope.launch {
                if (owner.isActive && gen == trackRequestGen && currentArtwork == null) currentArtwork = thumb.asImageBitmap()
            }
        }
        val (bmp, colors) = tryOrNull {
            ArtworkCache.loadBitmapAndPalette(
                song.coverUrl, song.songKey, song.coverReferer, 1024, playback = true, onPreview = preview,
            )
        } ?: return
        currentCoroutineContext().ensureActive()
        if (gen != trackRequestGen) return
        currentArtwork = bmp ?: currentArtwork
        fluidColors = colors
        // 压缩只做一次，切换音质复用已有封面，避免主线程反复编码。
        val bytes = withContext(Dispatchers.Default) {
            OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl, song.coverReferer))
        } ?: return
        if (gen != trackRequestGen) return
        artworkBytes = bytes
        OemPlaybackBridge.pushArtwork(song.songKey, bytes)
    }

    internal suspend fun loadQualities() {
        val song = currentSong ?: return
        if (!song.localUri.isNullOrBlank() || currentAudioUrl == null) return
        val version = bridge.playbackGeneration.value
        val gen = trackRequestGen
        val info = tryOrNull { bridge.fetchTrackQualities(song) } ?: return
        currentCoroutineContext().ensureActive()
        if (gen != trackRequestGen || version != bridge.playbackGeneration.value || currentSong?.songKey != song.songKey) return
        qualityInfo = info
        if (info.sourceName.isNotBlank()) qualitySourceName = info.sourceName
    }

    private fun trackUnavailable() {
        lyricStatus = LyricStatus.ERROR
        commentFeed.unavailable()
    }

    private suspend fun loadLyrics(song: SongModel, gen: Long) {
        try {
            val uri = song.localUri
            val payload = if (uri.isNullOrBlank()) bridge.loadLyricPayload(song)
                else withContext(Dispatchers.IO) { localLyrics(uri) }
            val parsed = withContext(Dispatchers.Default) { payload.parse() }
            currentCoroutineContext().ensureActive()
            if (gen != trackRequestGen) return
            lyrics = parsed
            lyricStatus = payload.status(parsed)
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            currentCoroutineContext().ensureActive()
            if (gen == trackRequestGen) lyricStatus = LyricStatus.ERROR
        }
    }

    /** 切换音质：按单曲可用档位校验、防抖取消并支持同 URL 短路，无缝回原进度续播。 */
    fun switchQuality(quality: String) {
        val song = currentSong ?: return
        val matched = availableQualities.firstOrNull { it.id == quality.trim() } ?: return
        if (!matched.available || !matched.selectable) {
            showToast(matched.reason?.takeIf { it.isNotBlank() } ?: "暂不可用")
            return
        }
        val version = bridge.playbackGeneration.value
        val gen = trackRequestGen
        if (catalogVersion != version) return
        qualityJob?.cancel()
        qualityJob = scope.launch {
            val epoch = PlayedAudioCache.epoch
            val remote = bridge.remoteBridgeOnline
            delay(160L)
            fun current() = isActive && gen == trackRequestGen && currentSong?.songKey == song.songKey &&
                version == bridge.playbackGeneration.value && epoch == PlayedAudioCache.epoch && remote == bridge.remoteBridgeOnline
            if (!current()) return@launch
            val audio = bridge.resolveAudioFull(song, matched.id, allowQualityDowngrade = false)
            try {
                if (!current()) return@launch
                if (audio == null || audio.unavailable || audio.url.isBlank()) {
                    showToast(audio?.unavailableMessage ?: "暂不支持 ${matched.label}，保持原音质")
                    return@launch
                }
                audio.qualitySwitchIssue(matched)?.let { showToast(it); return@launch }
                val same = currentAudioUrl == audio.url && OemPlaybackBridge.currentAudioHeaders == audio.headers &&
                    activePlayer?.playbackState == Player.STATE_READY
                if (!same) {
                    val token = cacheToken(remote, epoch, song, audio)
                    val item = buildMediaItem(song, Uri.parse(audio.url), artworkBytes, audio.mimeType, token, requestGen = gen)
                    val switched = tryOrNull { OemPlaybackBridge.switchStream?.invoke(item, audio.headers, ::current) } == true
                    currentCoroutineContext().ensureActive()
                    if (!current()) return@launch
                    if (!switched) {
                        bridge.discardAudio(song)
                        showToast("切换失败，保持原音质")
                        return@launch
                    }
                    OemPlaybackBridge.lastPlayedItem = item
                    OemPlaybackBridge.currentAudioHeaders = audio.headers
                    currentAudioUrl = audio.url
                }
                resolvedQualityId = matched.id
                currentActualQualityId = audio.actualQualityId
                resolvedQualityLabel = audio.qualityLabel
                localStore?.savePreferredQuality(song.sourceId, matched.id)
                cancelSkip()
                showToast(if (same) "当前已是 $qualityLabel 流" else "已切换至 $qualityLabel")
            } finally {
                if (audio?.url != currentAudioUrl) bridge.releaseStream(audio?.url)
            }
        }
    }

    fun enqueueNext(song: SongModel) {
        if (currentSong == null) {
            playSongList(listOf(song), 0)
            showToast("开始播放：${song.title}")
            return
        }
        queue.enqueueNext(song)
        syncQueueSnapshot()
        showToast("已设为下一首播放：${song.title}")
    }

    fun addToQueue(song: SongModel) {
        if (currentSong == null) {
            playSongList(listOf(song), 0)
            showToast("开始播放：${song.title}")
            return
        }
        queue.addToQueue(song)
        syncQueueSnapshot()
        showToast("已加入播放列表：${song.title}")
    }

    fun removeFromQueue(index: Int) {
        if (index !in queue.allTracks.indices) return
        val wasCurrent = index == queue.currentIndex
        val nextSong = queue.removeAt(index)
        syncQueueSnapshot()
        if (nextSong == null) {
            queueRevision++
            stopAndResetState()
            return
        }
        if (wasCurrent) {
            startTrackInternal(nextSong)
        }
    }

    fun moveQueueItem(fromIndex: Int, toIndex: Int) {
        if (queue.moveItem(fromIndex, toIndex)) syncQueueSnapshot()
    }

    fun clearQueue() {
        flushListeningRecord()
        queueRevision++
        queue.clear()
        syncQueueSnapshot()
        activePlaylistKey = null
        stopAndResetState()
        showToast("已清空播放列表")
    }

    fun togglePlayPause() {
        if (currentSong == null) return showToast("当前播放列表为空，请先选择曲目")
        if (isResolvingTrack || currentAudioUrl == null) return
        activePlayer?.let { if (it.playWhenReady) it.pause() else it.play() }
    }

    fun seekTo(ms: Long) {
        if (ms < 0L || currentSong == null) return
        val segmented = currentAudioUrl?.let(::isStreamRoute) == true
        val effective = if (segmented) ms else ms.coerceIn(0L, durationMs.takeIf { it > 0L } ?: Long.MAX_VALUE)
        positionMs = effective
        activePlayer?.seekTo(effective)
    }

    fun playNext(manual: Boolean = true) {
        if (currentSong == null) {
            if (manual) showToast("当前播放列表为空，请先选择曲目")
            return
        }
        if (manual) cancelSkip()
        val next = queue.moveNext(manual = manual)
        if (next != null) {
            flushListeningRecord()
            syncQueueSnapshot()
            startTrackInternal(next, manual)
        } else if (!manual) isPlaying = false
        else showToast("已是队列最后一首")
    }

    fun playPrevious() {
        if (currentSong == null) return showToast("当前播放列表为空，请先选择曲目")
        cancelSkip()
        val prev = queue.movePrevious() ?: queue.currentSong ?: return
        flushListeningRecord()
        syncQueueSnapshot()
        startTrackInternal(prev)
    }

    fun selectQueueIndex(index: Int) {
        if (index !in queue.allTracks.indices) return
        flushListeningRecord()
        queue.selectIndex(index)?.let { startTrackInternal(it) }
    }

    fun adjustLyricOffset(deltaMs: Long) { lyricOffsetMs += deltaMs }

    fun cycleLoopMode() {
        val all = LoopMode.entries
        val nextMode = all[(all.indexOf(loopMode) + 1) % all.size]
        loopMode = nextMode
        queue.loopMode = nextMode
        if (!queue.canAutoSkip) cancelSkip(reset = false)
        showToast("已切换为${loopModeLabel()}")
    }

    fun cycleSleepTimer() = timing.cycleSleepTimer()

    private fun syncQueueSnapshot() {
        val tracks = queue.allTracks
        if (allQueueTracks !== tracks) {
            allQueueTracks = tracks
            syncOemBrowsableQueue(tracks)
        }
        currentQueueIndex = queue.currentIndex
        if (!queue.canAutoSkip && autoSkip.message != null) cancelSkip(reset = false)
    }

    private suspend fun ensurePlayer(): Player? {
        boundPlayer?.let { return it }
        val current = mediaController
        if (current != null && current.isConnected) return current
        return controllerProvider?.invoke()?.also { mediaController = it }
    }

    private fun cancelSkip(reset: Boolean = true) {
        if (autoSkip.message != null && toastMessage == autoSkip.message) toastMessage = null
        autoSkip.cancel(reset)
    }

    internal fun onContextChanged(version: Long) {
        if (catalogVersion == version) return
        catalogVersion = version
        qualityJob?.cancel()
        qualityInfo = null
        cancelSkip()
    }

    internal fun onOutputReady() {
        cancelSkip()
        queue.confirmPlayback()
    }

    internal fun failPlayback(reason: String) {
        val song = currentSong ?: return
        bridge.discardAudio(song)
        if (currentAudioUrl == null) resolvedQualityLabel = "暂不可播"
        autoSkip.fail(reason)
    }

    internal fun ownsOutput(controller: Player): Boolean {
        val item = controller.currentMediaItem ?: return false
        val itemGen = item.mediaMetadata.extras?.getLong(EXTRA_TRACK_REQUEST_GEN, -1L) ?: -1L
        return !isResolvingTrack && currentAudioUrl != null && controller === activePlayer &&
            item.mediaId == currentSong?.songKey && (itemGen == -1L || itemGen == trackRequestGen)
    }

    private fun stopAndResetState() {
        trackRequestGen++
        cancelSkip()
        PlayedAudioCache.cancel()
        requests.cancel()
        qualityJob?.cancel()
        artworkBytes = null
        currentAudioUrl = null
        qualityInfo = null
        isResolvingTrack = false
        qualitySourceName = ""
        OemPlaybackBridge.isTransitioningTrack = false
        OemPlaybackBridge.currentTrackMeta = null
        OemPlaybackBridge.lastPlayedItem = null
        OemPlaybackBridge.currentAudioHeaders = emptyMap()
        activePlayer?.apply { stop(); clearMediaItems() }
        currentSong = null
        currentArtwork = null
        isPlaying = false
        positionMs = 0L
        durationMs = 0L
        lyrics = emptyList()
        lyricStatus = LyricStatus.EMPTY
        commentFeed.reset(null)
    }
}
