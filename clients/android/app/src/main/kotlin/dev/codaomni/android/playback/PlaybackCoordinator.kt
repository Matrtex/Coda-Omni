// Android 原生播放状态协调器：统一托管 Media3 Controller、音频流请求头透传、持久化偏好、队列增删、音质无缝切换与逐字歌词。

package dev.codaomni.android.playback

import android.net.Uri
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.media3.session.MediaController
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.ListeningRecordModel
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
    private val queue = QueueController()
    private var sleepJob: Job? = null
    private val requests = TrackRequests(scope)
    private var qualityJob: Job? = null
    private var artworkBytes: ByteArray? = null
    private var sessionStartedMs: Long = 0L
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
    var preferredQuality by mutableStateOf(localStore?.loadPreferredQuality()?.trim().orEmpty().ifEmpty { "lossless" })
        private set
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
    var commentsLoading by mutableStateOf(false)
        private set
    var lyricOffsetMs by mutableLongStateOf(0L)
        private set
    var loopMode by mutableStateOf(LoopMode.REPEAT_ALL)
        private set
    var sleepMinutesLeft by mutableIntStateOf(0)
        private set
    var toastMessage by mutableStateOf<String?>(null)
        private set
    var toastId by mutableIntStateOf(0)
        private set

    val records = mutableStateListOf<ListeningRecordModel>().apply {
        localStore?.loadHistory()?.let { addAll(it) }
    }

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

    fun flushListeningRecord() {
        val song = currentSong ?: return
        if (sessionStartedMs <= 0L) return
        val elapsed = System.currentTimeMillis() - sessionStartedMs
        sessionStartedMs = 0L
        if (elapsed >= 3000L) {
            records.add(
                0,
                ListeningRecordModel(song = song, playedAtMs = System.currentTimeMillis(), listenedMs = elapsed),
            )
            if (records.size > 120) records.removeRange(120, records.size)
            localStore?.saveHistory(records)
        }
    }

    fun playSongList(songs: List<SongModel>, startIndex: Int, playlistKey: String? = null) {
        if (songs.isEmpty()) {
            showToast("当前列表暂无可播放曲目")
            return
        }
        flushListeningRecord()
        queue.setQueue(songs, startIndex)
        syncQueueSnapshot()
        activePlaylistKey = playlistKey
        val song = queue.currentSong ?: return
        startTrackInternal(song)
    }

    private fun startTrackInternal(song: SongModel) {
        PlayedAudioCache.cancel()
        currentSong = song
        currentQueueIndex = queue.currentIndex
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        comments = emptyList()
        commentTotalCount = 0L
        commentSort = "hot"
        commentsLoading = false
        sessionStartedMs = 0L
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
        currentArtwork = ArtworkCache.preview(song.coverUrl, song.coverReferer)?.asImageBitmap()
        currentAudioUrl = null
        qualityInfo = null
        currentQualityId = ""
        resolvedQualityLabel = "加载中…"
        qualitySourceName = ""
        isResolvingTrack = true
        requests.start(
            local = !song.localUri.isNullOrBlank(),
            submit = {
                val started = System.nanoTime()
                try {
                    submitTrack(song)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    currentCoroutineContext().ensureActive()
                    LocalDiagnostics.record(DiagnosticEvent.REQUEST_ERROR, bridge.remoteBridgeOnline, started)
                    resolvedQualityLabel = "暂不可播"
                    showToast("加载歌曲失败，请稍后重试")
                    false
                }
            },
            onResolved = {
                isResolvingTrack = false
                OemPlaybackBridge.isTransitioningTrack = false
            },
            artwork = { loadArtwork(song) },
            qualities = { loadQualities(song) },
            lyrics = { loadLyrics(song) },
            loadComments = { loadComments(song) },
        )
    }

    private suspend fun submitTrack(song: SongModel): Boolean {
        val started = System.nanoTime()
        val remote = bridge.remoteBridgeOnline
        val epoch = PlayedAudioCache.epoch
        var cacheKey: String? = null
        val uri = if (!song.localUri.isNullOrBlank()) {
            OemPlaybackBridge.currentAudioHeaders = emptyMap()
            resolvedQualityLabel = "本地原声"
            currentAudioUrl = song.localUri
            Uri.parse(song.localUri)
        } else {
            val resolved = bridge.resolveAudioFull(
                song = song,
                quality = preferredQuality,
                allowQualityDowngrade = true,
                allowCrossSourceFallback = false,
            )
            currentCoroutineContext().ensureActive()
            if (resolved == null || resolved.unavailable || resolved.url.isBlank()) {
                LocalDiagnostics.record(DiagnosticEvent.UNAVAILABLE, remote, started)
                resolvedQualityLabel = "暂不可播"
                showToast(resolved?.unavailableMessage ?: "当前原平台暂不可播放该曲目")
                return false
            }
            OemPlaybackBridge.currentAudioHeaders = resolved.headers
            LocalDiagnostics.record(if (resolved.isTrial) DiagnosticEvent.TRIAL else DiagnosticEvent.RESOLVE, remote, started)
            cacheKey = audioKey(if (remote) bridge.baseUrl else "direct", epoch, song, resolved)
            resolvedQualityLabel = resolved.qualityLabel
            currentAudioUrl = resolved.url
            currentQualityId = resolved.qualityId.ifBlank { preferredQuality }
            qualitySourceName = resolved.sourceName
            if (resolved.isTrial) showToast("当前曲目仅支持原平台试听片段")
            Uri.parse(resolved.url)
        }
        val ctrl = ensureMediaController()
        currentCoroutineContext().ensureActive()
        if (ctrl == null) {
            showToast("播放器连接失败，请稍后重试")
            return false
        }
        if (epoch != PlayedAudioCache.epoch || remote != bridge.remoteBridgeOnline) return false
        val token = PlayedAudioCache.register(cacheKey, uri.toString())
        val item = buildMediaItem(song, uri, artworkBytes, token)
        OemPlaybackBridge.lastPlayedItem = item
        ctrl.setMediaItem(item)
        ctrl.prepare()
        ctrl.play()
        sessionStartedMs = System.currentTimeMillis()
        return true
    }

    private suspend fun loadArtwork(song: SongModel) {
        val owner = currentCoroutineContext()
        val preview: ((android.graphics.Bitmap) -> Unit)? = if (currentArtwork != null) null else { thumb ->
            scope.launch {
                if (owner.isActive && currentSong == song && currentArtwork == null) currentArtwork = thumb.asImageBitmap()
            }
        }
        val (bmp, colors) = runCatching {
            ArtworkCache.loadBitmapAndPalette(
                song.coverUrl, song.songKey, song.coverReferer, 1024, playback = true, onPreview = preview,
            )
        }.getOrNull() ?: return
        currentCoroutineContext().ensureActive()
        currentArtwork = bmp ?: currentArtwork
        fluidColors = colors
        // 压缩只做一次，切换音质复用已有封面，避免主线程反复编码。
        val bytes = withContext(Dispatchers.Default) {
            OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl, song.coverReferer))
        } ?: return
        artworkBytes = bytes
        OemPlaybackBridge.pushArtwork(song.songKey, bytes)
    }

    private suspend fun loadQualities(song: SongModel) {
        val info = runCatching { bridge.fetchTrackQualities(song) }.getOrNull() ?: return
        currentCoroutineContext().ensureActive()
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
        val target = matched.id
        val tierName = matched.label
        qualityJob?.cancel()
        qualityJob = scope.launch {
            val epoch = PlayedAudioCache.epoch
            val remote = bridge.remoteBridgeOnline
            delay(160L)
            if (currentSong?.songKey != song.songKey) return@launch
            val resolved = bridge.resolveAudioFull(
                song = song,
                quality = target,
                allowQualityDowngrade = false,
                allowCrossSourceFallback = false,
            )
            if (!isActive || epoch != PlayedAudioCache.epoch || remote != bridge.remoteBridgeOnline || currentSong?.songKey != song.songKey) return@launch
            if (resolved == null || resolved.unavailable || resolved.url.isBlank()) {
                showToast(resolved?.unavailableMessage ?: "当前曲目暂不支持 $tierName，保持原音质")
                return@launch
            }
            val issue = resolved.qualitySwitchIssue(matched)
            if (issue != null) {
                showToast(issue)
                return@launch
            }
            val resumePos = positionMs.coerceAtLeast(0L)
            val shouldResume = isPlaying
            preferredQuality = target
            localStore?.savePreferredQuality(target)
            resolvedQualityLabel = resolved.qualityLabel
            currentQualityId = target
            if (currentAudioUrl != null && resolved.url == currentAudioUrl) {
                showToast("当前已是 $qualityLabel 流")
                return@launch
            }
            currentAudioUrl = resolved.url
            OemPlaybackBridge.currentAudioHeaders = resolved.headers
            val key = audioKey(if (remote) bridge.baseUrl else "direct", epoch, song, resolved)
            val token = PlayedAudioCache.register(key, resolved.url)
            val item = buildMediaItem(song, Uri.parse(resolved.url), artworkBytes, token)
            OemPlaybackBridge.lastPlayedItem = item
            mediaController?.apply {
                setMediaItem(item, resumePos)
                prepare()
                if (shouldResume) play()
            }
            showToast("已切换至 $qualityLabel")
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
        requests.changeCommentSort()
    }

    private suspend fun loadComments(song: SongModel): Boolean {
        commentsLoading = true
        try {
            LocalDiagnostics.record(DiagnosticEvent.COMMENTS_PAGE, bridge.remoteBridgeOnline, cursor = 0)
            val (fetched, total) = bridge.fetchCommentsWithTotal(song, commentSort)
            currentCoroutineContext().ensureActive()
            val notes = comments.filter { it.id.startsWith("local-") }
            comments = notes + fetched
            commentTotalCount = total + notes.size
            return true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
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
        commentTotalCount += 1L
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
        mediaController?.let { if (it.isPlaying) it.pause() else it.play() }
    }

    fun seekTo(ms: Long) {
        mediaController?.seekTo(ms.coerceAtLeast(0L))
    }

    fun playNext(manual: Boolean = true) {
        if (currentSong == null) {
            if (manual) showToast("当前播放列表为空，请先选择曲目")
            return
        }
        val next = queue.moveNext(manual = manual)
        if (next != null) {
            flushListeningRecord()
            syncQueueSnapshot()
            startTrackInternal(next)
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
        val prev = queue.movePrevious() ?: return
        flushListeningRecord()
        syncQueueSnapshot()
        startTrackInternal(prev)
    }

    fun selectQueueIndex(index: Int) {
        if (index !in queue.allTracks.indices) return
        playSongList(queue.allTracks, index, playlistKey = activePlaylistKey)
    }

    fun adjustLyricOffset(deltaMs: Long) {
        lyricOffsetMs += deltaMs
    }

    fun cycleLoopMode() {
        val all = LoopMode.entries
        val nextMode = all[(all.indexOf(loopMode) + 1) % all.size]
        loopMode = nextMode
        queue.loopMode = nextMode
        showToast("已切换为${loopModeLabel()}")
    }

    fun cycleSleepTimer() {
        val presets = listOf(0, 15, 30, 60)
        val next = presets[(presets.indexOf(sleepMinutesLeft) + 1) % presets.size]
        sleepJob?.cancel()
        sleepMinutesLeft = next
        if (next > 0) {
            showToast("已开启 $next 分钟睡眠定时")
            sleepJob = scope.launch {
                while (sleepMinutesLeft > 0) {
                    delay(60_000L)
                    sleepMinutesLeft -= 1
                }
                mediaController?.pause()
            }
        } else {
            showToast("已关闭睡眠定时")
        }
    }

    private fun syncQueueSnapshot() {
        val tracks = queue.allTracks
        if (allQueueTracks !== tracks) {
            allQueueTracks = tracks
            syncOemBrowsableQueue(tracks)
        }
        currentQueueIndex = queue.currentIndex
    }

    private suspend fun ensureMediaController(): MediaController? {
        val current = mediaController
        if (current != null && current.isConnected) return current
        return controllerProvider?.invoke()?.also { mediaController = it }
    }

    private fun stopAndResetState() {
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
        comments = emptyList()
        commentTotalCount = 0L
        commentsLoading = false
    }
}
