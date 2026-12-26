// Android 原生播放状态协调器：统一托管 Media3 Controller、音频流请求头透传、持久化偏好、队列增删、音质无缝切换与逐字歌词。

package dev.codaomni.android.playback

import android.net.Uri
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.QualityTierOption
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.TrackQualitiesModel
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
) {
    private val queue = QueueController(waitForPlayback = true)
    private val autoSkip = AutoSkip(scope, { queue.canAutoSkip }, ::showToast, { playNext(manual = false) })
    var catalogVersion by mutableLongStateOf(bridge.playbackGeneration.value)
        private set
    private val requests = TrackRequests(scope)
    private var qualityJob: Job? = null
    private var artworkBytes: ByteArray? = null
    private val timing = PlaybackTiming(scope, localStore, ::showToast) { mediaController?.pause() }
    private var currentAudioUrl: String? = null

    var mediaController by mutableStateOf<MediaController?>(null)
        internal set
    internal var controllerProvider: (suspend () -> MediaController?)? = null
    var currentSong by mutableStateOf<SongModel?>(null)
        private set
    var isResolvingTrack by mutableStateOf(false)
        private set
    var currentQueueIndex by mutableIntStateOf(-1)
        private set
    var allQueueTracks by mutableStateOf<List<SongModel>>(emptyList())
        private set
    var activePlaylistKey by mutableStateOf<String?>(null)
        private set
    var currentArtwork by mutableStateOf<ImageBitmap?>(null)
        private set
    var fluidColors by mutableStateOf(FluidColors.seeded("Coda-Omni"))
        private set
    var isPlaying by mutableStateOf(false)
        internal set
    var positionMs by mutableLongStateOf(0L)
        internal set
    var durationMs by mutableLongStateOf(0L)
        internal set
    var currentQualityId by mutableStateOf("")
        private set
    private var resolvedQualityLabel by mutableStateOf("")
    private var qualityInfo by mutableStateOf<TrackQualitiesModel?>(null)
    val qualityLabel: String
        get() = qualityInfo?.currentLabel(currentQualityId, resolvedQualityLabel) ?: resolvedQualityLabel
    val availableQualities: List<QualityTierOption>
        get() = if (isResolvingTrack) emptyList() else qualityInfo?.menuQualities.orEmpty()
    var qualitySourceName by mutableStateOf("")
        private set
    var lyrics by mutableStateOf<List<LyricLineModel>>(emptyList())
        private set
    var comments by mutableStateOf<List<CommentItemModel>>(emptyList())
        private set
    var commentTotalCount by mutableLongStateOf(0L)
        private set
    var commentSort by mutableStateOf("hot")
        private set
    var commentOffset by mutableStateOf<Int?>(0)
        private set
    var commentError by mutableStateOf<String?>(null)
        private set
    var commentsLoading by mutableStateOf(false)
        private set
    var lyricOffsetMs by mutableLongStateOf(0L)
        private set
    var loopMode by mutableStateOf(LoopMode.REPEAT_ALL)
        private set
    val sleepMinutesLeft get() = timing.sleepMinutesLeft
    var toastMessage by mutableStateOf<String?>(null)
        private set
    var toastId by mutableIntStateOf(0)
        private set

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
        cancelSkip(manual)
        currentSong = song
        currentQueueIndex = queue.currentIndex
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        commentOffset = 0
        commentError = null
        comments = emptyList()
        commentTotalCount = 0L
        commentSort = "hot"
        commentsLoading = false
        timing.sessionStartedMs = 0L
        OemPlaybackBridge.isTransitioningTrack = true
        mediaController?.stop()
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
        currentArtwork = null
        currentAudioUrl = null
        qualityInfo = null
        currentQualityId = ""
        resolvedQualityLabel = "加载中…"
        qualitySourceName = ""
        isResolvingTrack = true
        requests.start(
            local = !song.localUri.isNullOrBlank(),
            submit = {
                try {
                    submitTrack(song)
                } catch (e: CancellationException) {
                    currentCoroutineContext().ensureActive()
                    resolvedQualityLabel = "播放请求已取消"
                    false
                } catch (_: Exception) {
                    currentCoroutineContext().ensureActive()
                    failPlayback("加载歌曲失败，请稍后重试")
                    false
                }
            },
            onResolved = {
                isResolvingTrack = false
                OemPlaybackBridge.isTransitioningTrack = false
            },
            artwork = { loadArtwork(song) },
            lyrics = { loadLyrics(song) },
            loadComments = { loadComments(song) },
        )
    }

    private suspend fun submitTrack(song: SongModel): Boolean {
        val version = bridge.playbackGeneration.value
        val local = song.localUri?.takeIf { it.isNotBlank() }
        val resolved = if (local == null) {
            val result = bridge.resolveAudioFull(
                song = song,
                quality = localStore?.loadPreferredQuality(song.sourceId).orEmpty(),
                allowQualityDowngrade = true,
                allowCrossSourceFallback = false,
            )
            currentCoroutineContext().ensureActive()
            if (version != bridge.playbackGeneration.value) return false
            if (result == null || result.unavailable || result.url.isBlank()) {
                failPlayback(result?.unavailableMessage ?: "当前原平台暂不可播放该曲目")
                return false
            }
            result
        } else null
        val ctrl = ensureMediaController()
        currentCoroutineContext().ensureActive()
        if (local == null && version != bridge.playbackGeneration.value) return false
        if (ctrl == null) {
            failPlayback("播放器连接失败，请稍后重试")
            return false
        }
        val url = local ?: requireNotNull(resolved).url
        val item = buildMediaItem(song, Uri.parse(url), artworkBytes, resolved?.mimeType)
        OemPlaybackBridge.currentAudioHeaders = resolved?.headers.orEmpty()
        resolvedQualityLabel = resolved?.qualityLabel ?: "本地原声"
        currentQualityId = resolved?.qualityId.orEmpty()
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
    }

    private suspend fun loadArtwork(song: SongModel) {
        val (bmp, colors) = runCatching {
            ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey)
        }.getOrNull() ?: return
        currentCoroutineContext().ensureActive()
        currentArtwork = bmp
        fluidColors = colors
        // 压缩只做一次，切换音质复用已有封面，避免主线程反复编码。
        val bytes = withContext(Dispatchers.Default) {
            OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl))
        } ?: return
        artworkBytes = bytes
        OemPlaybackBridge.pushArtwork(song.songKey, bytes)
    }

    internal suspend fun loadQualities() {
        val song = currentSong ?: return
        if (!song.localUri.isNullOrBlank() || currentAudioUrl == null) return
        val version = bridge.playbackGeneration.value
        val info = runCatching { bridge.fetchTrackQualities(song) }.getOrNull() ?: return
        currentCoroutineContext().ensureActive()
        if (version != bridge.playbackGeneration.value || currentSong?.songKey != song.songKey) return
        qualityInfo = info
        if (info.sourceName.isNotBlank()) qualitySourceName = info.sourceName
    }

    private suspend fun loadLyrics(song: SongModel) {
        val (lrc, trans, roman) = runCatching { bridge.resolveLyrics(song) }.getOrNull() ?: return
        if (lrc.isNullOrBlank()) return
        lyrics = withContext(Dispatchers.Default) {
            runCatching { LyricParser.parseLrc(lrc, trans, roman) }.getOrDefault(emptyList())
        }
    }

    /** 切换音质：按单曲可用档位校验、防抖取消并支持同 URL 短路，无缝回原进度续播。 */
    fun switchQuality(quality: String) {
        val song = currentSong ?: return
        val matched = availableQualities.firstOrNull { it.id == quality.trim() } ?: return
        if (!matched.available || !matched.selectable) {
            showToast(matched.reason ?: "当前曲目暂不支持该音质档位")
            return
        }
        val version = bridge.playbackGeneration.value
        if (catalogVersion != version) return
        qualityJob?.cancel()
        qualityJob = scope.launch {
            delay(160L)
            fun current() = isActive && currentSong?.songKey == song.songKey && version == bridge.playbackGeneration.value
            if (!current()) return@launch
            val audio = bridge.resolveAudioFull(song, matched.id, allowQualityDowngrade = false)
            if (!current()) return@launch
            if (audio == null || audio.unavailable || audio.url.isBlank()) {
                showToast(audio?.unavailableMessage ?: "暂不支持 ${matched.label}，保持原音质")
                return@launch
            }
            audio.qualitySwitchIssue(matched)?.let { showToast(it); return@launch }
            val same = currentAudioUrl == audio.url && OemPlaybackBridge.currentAudioHeaders == audio.headers &&
                mediaController?.playbackState == Player.STATE_READY
            if (!same) {
                val item = buildMediaItem(song, Uri.parse(audio.url), artworkBytes, audio.mimeType)
                val switched = runCatching { OemPlaybackBridge.switchStream?.invoke(item, audio.headers, ::current) }.getOrNull()
                if (!current()) return@launch
                if (switched != true) {
                    bridge.discardAudio(song)
                    showToast("切换失败，保持原音质")
                    return@launch
                }
                OemPlaybackBridge.lastPlayedItem = item
                OemPlaybackBridge.currentAudioHeaders = audio.headers
                currentAudioUrl = audio.url
            }
            currentQualityId = matched.id
            resolvedQualityLabel = audio.qualityLabel
            localStore?.savePreferredQuality(song.sourceId, matched.id)
            cancelSkip()
            showToast(if (same) "当前已是 $qualityLabel 流" else "已切换至 $qualityLabel")
        }
    }

    fun showComments(visible: Boolean) {
        requests.showComments(visible)
        if (!visible) commentsLoading = false
    }

    fun switchCommentSort(sort: String) {
        val normalized = if (sort.equals("latest", true)) "latest" else "hot"
        if (commentSort == normalized && (commentsLoading || comments.isNotEmpty())) return
        commentSort = normalized
        commentError = null
        commentOffset = 0
        commentTotalCount = 0
        comments = comments.filter { it.id.startsWith("local-") }
        commentsLoading = false
        requests.changeCommentSort()
    }

    fun moreComments() {
        if (commentOffset != null && !commentsLoading) requests.moreComments()
    }

    private suspend fun loadComments(song: SongModel): Boolean {
        val offset = commentOffset ?: return true
        val sort = commentSort
        commentsLoading = true
        commentError = null
        try {
            val page = bridge.fetchCommentPage(song, sort, offset)
            currentCoroutineContext().ensureActive()
            if (sort != commentSort || currentSong?.songKey != song.songKey) return false
            val merged = (comments + page.items).distinctBy { it.id }
            check(page.next == null || merged.size > comments.size)
            comments = merged
            commentOffset = page.next
            commentTotalCount = page.total.coerceAtLeast(0)
            return true
        } catch (e: CancellationException) {
            throw e
        } catch (_: UnsupportedOperationException) {
            commentError = "当前来源不支持评论"
            commentOffset = null
            return true
        } catch (_: Exception) {
            currentCoroutineContext().ensureActive()
            commentError = "评论加载失败，点击重试"
            return false
        } finally {
            if (currentCoroutineContext().isActive) commentsLoading = false
        }
    }

    /** 在本地评论流中追加一条听歌随笔记录。 */
    fun submitLocalCommentNote(content: String) {
        val clean = content.trim()
        if (clean.isEmpty()) return
        val note = CommentItemModel(
            id = "local-${System.currentTimeMillis()}",
            nickname = "我的听歌随笔",
            content = clean,
            likedCount = 0,
            avatarUrl = null,
            timeLabel = "刚刚",
        )
        comments = listOf(note) + comments
        showToast("已记录听歌随笔")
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
        if (queue.moveItem(fromIndex, toIndex)) {
            syncQueueSnapshot()
        }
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
        if (currentSong == null) {
            showToast("当前播放列表为空，请先选择曲目")
            return
        }
        if (isResolvingTrack || currentAudioUrl == null) return
        mediaController?.let { if (it.playWhenReady) it.pause() else it.play() }
    }

    fun seekTo(ms: Long) {
        mediaController?.seekTo(ms.coerceAtLeast(0L))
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
        } else if (!manual) {
            isPlaying = false
        } else {
            showToast("已是队列最后一首")
        }
    }

    fun playPrevious() {
        if (currentSong == null) {
            showToast("当前播放列表为空，请先选择曲目")
            return
        }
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

    fun adjustLyricOffset(deltaMs: Long) {
        lyricOffsetMs += deltaMs
    }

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

    private suspend fun ensureMediaController(): MediaController? {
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

    internal fun ownsOutput(controller: MediaController): Boolean =
        !isResolvingTrack && currentAudioUrl != null && controller === mediaController &&
            controller.currentMediaItem?.mediaId == currentSong?.songKey

    private fun stopAndResetState() {
        cancelSkip()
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
        mediaController?.apply {
            stop()
            clearMediaItems()
        }
        currentSong = null
        currentArtwork = null
        isPlaying = false
        positionMs = 0L
        durationMs = 0L
        lyrics = emptyList()
        commentOffset = 0
        commentError = null
        comments = emptyList()
        commentTotalCount = 0L
        commentsLoading = false
    }
}
