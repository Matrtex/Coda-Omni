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
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.MediaController
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.QualityTierOption
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Stable
class PlaybackCoordinator(
    private val bridge: BridgeApiClient,
    private val scope: CoroutineScope,
    private val localStore: AndroidLocalStore? = null,
) {
    private val queue = QueueController()
    private var sleepJob: Job? = null
    private var loadJob: Job? = null
    private var lyricsJob: Job? = null
    private var qualitiesJob: Job? = null
    private var qualityJob: Job? = null
    private var commentJob: Job? = null
    private var artworkJob: Job? = null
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
    var preferredQuality by mutableStateOf(MusicFormatters.normalizeQuality(localStore?.loadPreferredQuality()))
        private set
    var currentQualityId by mutableStateOf(MusicFormatters.normalizeQuality(localStore?.loadPreferredQuality()))
        private set
    var qualityLabel by mutableStateOf("无损")
        private set
    var availableQualities by mutableStateOf<List<QualityTierOption>>(emptyList())
        private set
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
        currentSong = song
        currentQueueIndex = queue.currentIndex
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        comments = emptyList()
        commentTotalCount = 0L
        commentSort = "hot"
        commentsLoading = false
        sessionStartedMs = System.currentTimeMillis()
        OemPlaybackBridge.isTransitioningTrack = true
        OemPlaybackBridge.currentTrackMeta = OemTrackMetaSnapshot(
            mediaId = song.songKey,
            title = song.title,
            artist = song.artistText,
            album = song.albumName.ifBlank { song.artistText },
            durationMs = song.durationMs,
            coverUrl = song.coverUrl,
        )
        syncOemBrowsableQueue()

        artworkJob?.cancel()
        artworkJob = scope.launch {
            val (bmp, colors) = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey)
            if (currentSong?.songKey == song.songKey) {
                currentArtwork = bmp
                fluidColors = colors
                val liveBytes = OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl))
                if (liveBytes != null) {
                    OemPlaybackBridge.pushArtwork(song.songKey, liveBytes)
                }
            }
        }

        qualitiesJob?.cancel()
        qualityJob?.cancel()
        commentJob?.cancel()
        lyricsJob?.cancel()
        loadJob?.cancel()
        currentAudioUrl = null
        isResolvingTrack = true

        // 歌词与单曲音质能力目录并行加载
        lyricsJob = scope.launch {
            val (lrc, trans, roman) = runCatching { bridge.resolveLyrics(song) }.getOrDefault(Triple(null, null, null))
            if (currentSong?.songKey == song.songKey) {
                lyrics = if (!lrc.isNullOrBlank()) LyricParser.parseLrc(lrc, trans, roman) else emptyList()
            }
        }
        if (song.localUri.isNullOrBlank()) {
            availableQualities = emptyList()
            qualitySourceName = ""
            qualitiesJob = scope.launch {
                val qInfo = runCatching { bridge.fetchTrackQualities(song) }.getOrNull()
                if (qInfo != null && currentSong?.songKey == song.songKey) {
                    availableQualities = qInfo.qualities
                    qualitySourceName = qInfo.sourceName
                }
            }
        } else {
            availableQualities = listOf(QualityTierOption("lossless", "本地原声", "FLAC"))
            qualitySourceName = "本地离线"
            currentQualityId = "lossless"
        }

        loadJob = scope.launch {
            try {
                val playUri = if (!song.localUri.isNullOrBlank()) {
                    OemPlaybackBridge.currentAudioHeaders = emptyMap()
                    qualityLabel = "无损 · 本地"
                    currentAudioUrl = song.localUri
                    Uri.parse(song.localUri)
                } else {
                    val resolved = bridge.resolveAudioFull(
                        song = song,
                        quality = preferredQuality,
                        allowQualityDowngrade = true,
                        allowCrossSourceFallback = false,
                    )
                    if (currentSong?.songKey != song.songKey) return@launch
                    if (resolved == null || resolved.unavailable || resolved.url.isBlank()) {
                        qualityLabel = "暂不可播"
                        mediaController?.pause()
                        showToast(resolved?.unavailableMessage ?: "当前原平台暂不可播放该曲目")
                        return@launch
                    }
                    OemPlaybackBridge.currentAudioHeaders = resolved.headers
                    qualityLabel = resolved.qualityLabel
                    currentAudioUrl = resolved.url
                    currentQualityId = resolved.qualityId.ifBlank { preferredQuality }
                    if (resolved.sourceName.isNotBlank() && qualitySourceName.isBlank()) {
                        qualitySourceName = resolved.sourceName
                    }
                    if (resolved.isTrial) {
                        showToast("当前曲目仅支持原平台试听片段")
                    }
                    Uri.parse(resolved.url)
                }
                if (currentSong?.songKey != song.songKey) return@launch
                val item = buildMediaItem(song, playUri)
                OemPlaybackBridge.lastPlayedItem = item
                val ctrl = ensureMediaController()
                ctrl?.apply {
                    setMediaItem(item)
                    prepare()
                    play()
                }
                OemPlaybackBridge.isTransitioningTrack = false
                // 评论在开播后低优先级异步拉取，绝不阻塞切歌与音轨起播
                commentJob = scope.launch {
                    delay(450L)
                    if (currentSong?.songKey != song.songKey) return@launch
                    val (fetchedComments, total) = runCatching {
                        bridge.fetchCommentsWithTotal(song, commentSort)
                    }.getOrDefault(emptyList<CommentItemModel>() to 0L)
                    if (currentSong?.songKey == song.songKey) {
                        comments = fetchedComments
                        commentTotalCount = total
                    }
                }
            } finally {
                if (currentSong?.songKey == song.songKey) {
                    isResolvingTrack = false
                    OemPlaybackBridge.isTransitioningTrack = false
                }
            }
        }
    }

    /** 切换音质：按单曲可用档位校验、防抖取消并支持同 URL 短路，无缝回原进度续播。 */
    fun switchQuality(quality: String) {
        val target = quality.trim()
        if (target.isEmpty()) return
        val matched = availableQualities.firstOrNull { it.id.equals(target, ignoreCase = true) }
        if (matched != null && (!matched.available || !matched.selectable)) {
            showToast(matched.reason ?: "当前曲目暂不支持该音质档位")
            return
        }
        val normalized = MusicFormatters.normalizeQuality(target)
        preferredQuality = normalized
        localStore?.savePreferredQuality(normalized)
        val tierName = matched?.label
            ?: MusicFormatters.qualityTiers.firstOrNull { it.id == normalized }?.label
            ?: MusicFormatters.formatQualityLabel(normalized)
        val song = currentSong
        if (song == null) {
            showToast("首选音质已设为 $tierName")
            return
        }
        if (!song.localUri.isNullOrBlank()) {
            showToast("本地音频保持无损，在线首选音质已设为 $tierName")
            return
        }
        val resumePos = positionMs.coerceAtLeast(0L)
        val shouldResume = isPlaying
        qualityJob?.cancel()
        qualityJob = scope.launch {
            delay(160L)
            if (currentSong?.songKey != song.songKey) return@launch
            val resolved = bridge.resolveAudioFull(
                song = song,
                quality = target,
                allowQualityDowngrade = false,
                allowCrossSourceFallback = false,
            )
            if (currentSong?.songKey != song.songKey) return@launch
            if (resolved == null || resolved.unavailable || resolved.url.isBlank()) {
                showToast(resolved?.unavailableMessage ?: "当前曲目暂不支持 $tierName，保持原音质")
                return@launch
            }
            qualityLabel = resolved.qualityLabel
            currentQualityId = resolved.qualityId.ifBlank { target }
            if (currentAudioUrl != null && resolved.url == currentAudioUrl) {
                showToast("当前已是 ${resolved.qualityLabel} 流")
                return@launch
            }
            currentAudioUrl = resolved.url
            OemPlaybackBridge.currentAudioHeaders = resolved.headers
            val item = buildMediaItem(song, Uri.parse(resolved.url))
            OemPlaybackBridge.lastPlayedItem = item
            mediaController?.apply {
                setMediaItem(item, resumePos)
                prepare()
                if (shouldResume) play()
            }
            showToast("已切换至 ${resolved.qualityLabel}")
        }
    }

    /** 切换评论排序（hot 热门 / latest 最新）并同步更新评论列表与总评论数。 */
    fun switchCommentSort(sort: String) {
        val normalized = if (sort.equals("latest", ignoreCase = true)) "latest" else "hot"
        if (commentSort == normalized && comments.isNotEmpty()) return
        commentSort = normalized
        val song = currentSong ?: return
        commentJob?.cancel()
        commentsLoading = true
        commentJob = scope.launch {
            val (fetched, total) = bridge.fetchCommentsWithTotal(song, normalized)
            if (currentSong?.songKey == song.songKey) {
                comments = fetched
                if (total > 0L) commentTotalCount = total
                commentsLoading = false
            }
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
        syncOemBrowsableQueue()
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
        syncOemBrowsableQueue()
        showToast("已加入播放列表：${song.title}")
    }

    fun removeFromQueue(index: Int) {
        if (index !in queue.allTracks.indices) return
        val wasCurrent = index == queue.currentIndex
        val nextSong = queue.removeAt(index)
        syncQueueSnapshot()
        syncOemBrowsableQueue()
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
            syncOemBrowsableQueue()
        }
    }

    fun clearQueue() {
        flushListeningRecord()
        queue.clear()
        syncQueueSnapshot()
        activePlaylistKey = null
        OemPlaybackBridge.hasQueue = false
        OemPlaybackBridge.browsableItems = emptyList()
        stopAndResetState()
        showToast("已清空播放列表")
    }

    fun togglePlayPause() {
        if (currentSong == null) {
            showToast("当前播放列表为空，请先选择曲目")
            return
        }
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
        allQueueTracks = queue.allTracks
        currentQueueIndex = queue.currentIndex
    }

    private suspend fun ensureMediaController(): MediaController? {
        val current = mediaController
        if (current != null && current.isConnected) return current
        return controllerProvider?.invoke()?.also { mediaController = it }
    }

    private fun stopAndResetState() {
        loadJob?.cancel()
        qualitiesJob?.cancel()
        qualityJob?.cancel()
        commentJob?.cancel()
        artworkJob?.cancel()
        currentAudioUrl = null
        availableQualities = emptyList()
        qualitySourceName = ""
        OemPlaybackBridge.isTransitioningTrack = false
        OemPlaybackBridge.currentTrackMeta = null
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

    private fun syncOemBrowsableQueue() {
        OemPlaybackBridge.hasQueue = queue.allTracks.size > 1
        OemPlaybackBridge.browsableItems = queue.allTracks.take(30).map { track ->
            MediaItem.Builder()
                .setMediaId(track.songKey)
                .setMediaMetadata(
                    MediaMetadata.Builder()
                        .setTitle(track.title)
                        .setDisplayTitle(track.title)
                        .setSubtitle(track.artistText)
                        .setArtist(track.artistText)
                        .setAlbumTitle(track.albumName.ifBlank { track.artistText })
                        .setIsPlayable(true)
                        .setIsBrowsable(false)
                        .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
                        .build(),
                )
                .build()
        }
    }

    private fun buildMediaItem(song: SongModel, playUri: Uri): MediaItem {
        val coverBytes = OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl))
        val metaBuilder = MediaMetadata.Builder()
            .setTitle(song.title)
            .setDisplayTitle(song.title)
            .setSubtitle(song.artistText)
            .setArtist(song.artistText)
            .setAlbumTitle(song.albumName.ifBlank { song.artistText })
            .setIsPlayable(true)
            .setIsBrowsable(false)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
        if (song.durationMs > 0L) {
            metaBuilder.setDurationMs(song.durationMs)
        }
        if (!song.coverUrl.isNullOrBlank()) {
            metaBuilder.setArtworkUri(Uri.parse(song.coverUrl))
        }
        if (coverBytes != null) {
            metaBuilder.setArtworkData(coverBytes, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
        }
        return MediaItem.Builder()
            .setMediaId(song.songKey)
            .setUri(playUri)
            .setMediaMetadata(metaBuilder.build())
            .build()
    }
}
