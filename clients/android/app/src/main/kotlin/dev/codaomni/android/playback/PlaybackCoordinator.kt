// Android 原生播放状态协调器：统一托管 Media3 Controller、队列切换、封面流光提取、逐字歌词、睡眠定时与听歌记录。

package dev.codaomni.android.playback

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.core.content.ContextCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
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
) {
    private val queue = QueueController()
    private var sleepJob: Job? = null
    private var loadJob: Job? = null
    private var artworkJob: Job? = null
    private var sessionStartedMs: Long = 0L

    var mediaController by mutableStateOf<MediaController?>(null)
        internal set
    var currentSong by mutableStateOf<SongModel?>(null)
        private set
    var currentQueueIndex by mutableIntStateOf(-1)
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
    var qualityLabel by mutableStateOf("标准")
        private set
    var lyrics by mutableStateOf<List<LyricLineModel>>(emptyList())
        private set
    var comments by mutableStateOf<List<CommentItemModel>>(emptyList())
        private set
    var lyricOffsetMs by mutableLongStateOf(0L)
        private set
    var loopMode by mutableStateOf(LoopMode.REPEAT_ALL)
        private set
    var sleepMinutesLeft by mutableIntStateOf(0)
        private set

    val records = mutableStateListOf<ListeningRecordModel>()
    val allQueueTracks: List<SongModel> get() = queue.allTracks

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
        }
    }

    fun playSongList(songs: List<SongModel>, startIndex: Int) {
        if (songs.isEmpty()) return
        flushListeningRecord()
        queue.setQueue(songs, startIndex)
        val song = queue.currentSong ?: return
        currentSong = song
        currentQueueIndex = queue.allTracks.indexOf(song)
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        comments = emptyList()
        sessionStartedMs = System.currentTimeMillis()

        OemPlaybackBridge.hasQueue = queue.allTracks.size > 1
        OemPlaybackBridge.browsableItems = queue.allTracks.take(30).map { track ->
            MediaItem.Builder()
                .setMediaId(track.songKey)
                .setMediaMetadata(
                    MediaMetadata.Builder()
                        .setTitle(track.title)
                        .setArtist(track.artistText)
                        .setAlbumTitle(track.albumName.ifBlank { track.artistText })
                        .setIsPlayable(true)
                        .setIsBrowsable(false)
                        .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
                        .build(),
                )
                .build()
        }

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

        loadJob?.cancel()
        loadJob = scope.launch {
            val playUri = if (!song.localUri.isNullOrBlank()) {
                qualityLabel = "无损 · 本地"
                Uri.parse(song.localUri)
            } else {
                val resolved = bridge.resolveAudio(song) ?: return@launch
                if (currentSong?.songKey != song.songKey) return@launch
                qualityLabel = resolved.second
                Uri.parse(resolved.first)
            }
            if (currentSong?.songKey != song.songKey) return@launch
            val coverBytes = OemMediaCompat.bitmapToArtworkBytes(ArtworkCache.getCachedBitmap(song.coverUrl))
            val metaBuilder = MediaMetadata.Builder()
                .setTitle(song.title)
                .setArtist(song.artistText)
                .setAlbumTitle(song.albumName.ifBlank { song.artistText })
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            if (!song.coverUrl.isNullOrBlank()) {
                metaBuilder.setArtworkUri(Uri.parse(song.coverUrl))
            }
            if (coverBytes != null) {
                metaBuilder.setArtworkData(coverBytes, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
            }
            val item = MediaItem.Builder()
                .setMediaId(song.songKey)
                .setUri(playUri)
                .setMediaMetadata(metaBuilder.build())
                .build()
            OemPlaybackBridge.lastPlayedItem = item
            mediaController?.apply {
                setMediaItem(item)
                prepare()
                play()
            }
            val (lrc, trans, roman) = bridge.resolveLyrics(song)
            if (currentSong?.songKey != song.songKey) return@launch
            lyrics = if (!lrc.isNullOrBlank()) LyricParser.parseLrc(lrc, trans, roman) else emptyList()
            val fetchedComments = bridge.fetchComments(song)
            if (currentSong?.songKey == song.songKey) {
                comments = fetchedComments
            }
        }
    }

    fun togglePlayPause() {
        mediaController?.let { if (it.isPlaying) it.pause() else it.play() }
    }

    fun seekTo(ms: Long) {
        mediaController?.seekTo(ms)
    }

    fun playNext(manual: Boolean = true) {
        val next = queue.moveNext(manual = manual)
        if (next != null) {
            playSongList(queue.allTracks, queue.allTracks.indexOf(next))
        } else if (!manual) {
            isPlaying = false
        }
    }

    fun playPrevious() {
        queue.movePrevious()?.let { playSongList(queue.allTracks, queue.allTracks.indexOf(it)) }
    }

    fun selectQueueIndex(index: Int) {
        playSongList(queue.allTracks, index)
    }

    fun adjustLyricOffset(deltaMs: Long) {
        lyricOffsetMs += deltaMs
    }

    fun cycleLoopMode() {
        val all = LoopMode.entries
        val nextMode = all[(all.indexOf(loopMode) + 1) % all.size]
        loopMode = nextMode
        queue.loopMode = nextMode
    }

    fun cycleSleepTimer() {
        val presets = listOf(0, 15, 30, 60)
        val next = presets[(presets.indexOf(sleepMinutesLeft) + 1) % presets.size]
        sleepJob?.cancel()
        sleepMinutesLeft = next
        if (next > 0) {
            sleepJob = scope.launch {
                while (sleepMinutesLeft > 0) {
                    delay(60_000L)
                    sleepMinutesLeft -= 1
                }
                mediaController?.pause()
            }
        }
    }
}

@Composable
fun rememberPlaybackCoordinator(
    context: Context,
    bridge: BridgeApiClient,
): PlaybackCoordinator {
    val scope = rememberCoroutineScope()
    val coordinator = remember(bridge) { PlaybackCoordinator(bridge, scope) }

    DisposableEffect(coordinator.mediaController) {
        val ctrl = coordinator.mediaController
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(state: Int) {
                if (state == Player.STATE_ENDED) {
                    coordinator.playNext(manual = false)
                }
            }
        }
        ctrl?.addListener(listener)
        onDispose { ctrl?.removeListener(listener) }
    }

    DisposableEffect(coordinator) {
        OemPlaybackBridge.onSkipNext = { coordinator.playNext(manual = true) }
        OemPlaybackBridge.onSkipPrevious = { coordinator.playPrevious() }
        onDispose {
            OemPlaybackBridge.onSkipNext = null
            OemPlaybackBridge.onSkipPrevious = null
        }
    }

    DisposableEffect(context) {
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener(
            {
                coordinator.mediaController = runCatching { future.get() }.getOrNull()
            },
            ContextCompat.getMainExecutor(context),
        )
        onDispose {
            coordinator.mediaController = null
            MediaController.releaseFuture(future)
        }
    }

    LaunchedEffect(coordinator.mediaController) {
        while (true) {
            coordinator.mediaController?.let { ctrl ->
                coordinator.isPlaying = ctrl.isPlaying
                coordinator.positionMs = ctrl.currentPosition.coerceAtLeast(0L)
                if (ctrl.duration > 0L) coordinator.durationMs = ctrl.duration
            }
            delay(200L)
        }
    }

    return coordinator
}
