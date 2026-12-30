// Android 原生 Media3 后台播放服务：动态音频请求头透传、纯白单色岛标、全厂商灵动岛/原子岛/流体云/实况窗识别与蓝牙车机断点续播。

package dev.codaomni.android.playback

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.core.app.NotificationCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaNotification
import androidx.media3.session.MediaSession
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import dev.codaomni.android.MainActivity
import dev.codaomni.android.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel

@OptIn(UnstableApi::class)
class CodaPlaybackService : MediaLibraryService() {
    companion object {
        private const val LEGACY_PLAYBACK_CHANNEL_ID = "coda_omni_media_playback"
        private const val PLAYBACK_CHANNEL_ID = OemPlaybackBridge.PLAYBACK_CHANNEL_ID
        private const val ROOT_ID = "coda_omni_root"
        private const val RECENT_FOLDER_ID = "coda_omni_recent"
        private const val DEFAULT_AUDIO_UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"
    }

    private var mediaSession: MediaLibrarySession? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var activeSessions = SegmentedSessionRegistry()
    private var lastTitle: String = ""
    @Volatile
    private var liveArtworkMediaId: String = ""
    @Volatile
    private var liveArtworkBytes: ByteArray? = null

    override fun onCreate() {
        super.onCreate()
        PlayedAudioCache.initialize(this)
        ensurePlaybackNotificationChannel()
        val defaultProvider = DefaultMediaNotificationProvider.Builder(this)
            .setChannelId(PLAYBACK_CHANNEL_ID)
            .build()
            .apply { setSmallIcon(R.drawable.ic_stat_coda_music) }

        fun enforceLockscreenFlags(notif: MediaNotification, session: MediaSession): MediaNotification {
            val player = session.player
            val activePlay = (player.playWhenReady &&
                player.playbackState != Player.STATE_IDLE &&
                player.playbackState != Player.STATE_ENDED) ||
                OemPlaybackBridge.isTransitioningTrack
            notif.notification.visibility = Notification.VISIBILITY_PUBLIC
            notif.notification.category = NotificationCompat.CATEGORY_TRANSPORT
            if (activePlay) {
                notif.notification.flags = notif.notification.flags or Notification.FLAG_ONGOING_EVENT
            }
            return notif
        }

        val notifProvider = object : MediaNotification.Provider {
            override fun createNotification(
                mediaSession: MediaSession,
                customLayout: ImmutableList<CommandButton>,
                actionFactory: MediaNotification.ActionFactory,
                onNotificationChangedCallback: MediaNotification.Provider.Callback,
            ): MediaNotification {
                // 同时包裹异步封面回调，防止 DefaultMediaNotificationProvider 异步回写时抹掉 VISIBILITY_PUBLIC 与 FLAG_ONGOING_EVENT
                val wrappedCallback = MediaNotification.Provider.Callback { updated ->
                    onNotificationChangedCallback.onNotificationChanged(enforceLockscreenFlags(updated, mediaSession))
                }
                val base = defaultProvider.createNotification(
                    mediaSession,
                    customLayout,
                    actionFactory,
                    wrappedCallback,
                )
                return enforceLockscreenFlags(base, mediaSession)
            }

            override fun handleCustomCommand(session: MediaSession, action: String, extras: Bundle): Boolean {
                return defaultProvider.handleCustomCommand(session, action, extras)
            }
        }
        setMediaNotificationProvider(notifProvider)
        setListener(object : Listener {
            override fun onForegroundServiceStartNotAllowedException() {
                // Android 14/15 后台拉起前台服务受限时静默兜底，避免服务崩溃导致会话注销
            }
        })

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        fun sourceFactory(
            headers: Map<String, String>? = null,
            sessions: SegmentedSessionRegistry = activeSessions,
        ): StreamSourceFactory {
            val base = DefaultHttpDataSource.Factory()
                .setAllowCrossProtocolRedirects(true)
                .setConnectTimeoutMs(10_000)
                .setReadTimeoutMs(15_000)
                .setUserAgent(DEFAULT_AUDIO_UA)
            val http = DataSource.Factory {
                val ds = base.createDataSource().apply {
                    (headers ?: OemPlaybackBridge.currentAudioHeaders).forEach { (key, value) ->
                        if (key.isNotBlank() && value.isNotBlank()) setRequestProperty(key, value)
                    }
                }
                PlayedAudioSource(ds)
            }
            return StreamSourceFactory(
                DefaultMediaSourceFactory(DefaultDataSource.Factory(this, http)),
                sessions = sessions,
            )
        }

        fun createPlayer(
            sessions: SegmentedSessionRegistry = activeSessions,
            headers: Map<String, String>? = null,
        ): Pair<ExoPlayer, ActiveManifestHolder> {
            val holder = ActiveManifestHolder()
            val player = ExoPlayer.Builder(this, segmentedRenderers(this, holder, sessions))
                .setMediaSourceFactory(sourceFactory(headers, sessions))
                .setAudioAttributes(audioAttributes, true)
                .setHandleAudioBecomingNoisy(true)
                .setWakeMode(C.WAKE_MODE_NETWORK)
                .build().also { SegmentTiming.observe(it) }
            return player to holder
        }

        fun bindPlayer(
            exoPlayer: ExoPlayer,
            holder: ActiveManifestHolder,
            sessions: SegmentedSessionRegistry,
            headers: Map<String, String>? = null,
        ): SegmentedForwardingPlayer {
            // 通过 SegmentedForwardingPlayer 统一承载分段清单刷新重选、终态帧校验、规范元数据与切歌能力
            val forwarding = object : SegmentedForwardingPlayer(
                exoPlayer = exoPlayer,
                activeManifest = holder,
                sessions = sessions,
                createMediaSource = { item -> sourceFactory(headers, sessions).createMediaSource(item) },
                mainScope = serviceScope,
            ) {
                override fun getMediaMetadata(): MediaMetadata {
                    val base = super.getMediaMetadata()
                    val curId = currentMediaItem?.mediaId.orEmpty()
                    val snap = OemPlaybackBridge.currentTrackMeta?.takeIf { curId.isNotEmpty() && it.mediaId == curId }
                    val art = liveArtworkBytes?.takeIf { curId.isNotEmpty() && curId == liveArtworkMediaId }
                    if (snap == null && art == null) return base
                    val builder = base.buildUpon()
                    if (snap != null) {
                        if (snap.title.isNotBlank()) {
                            builder.setTitle(snap.title).setDisplayTitle(snap.title)
                        }
                        if (snap.artist.isNotBlank()) {
                            builder.setArtist(snap.artist).setSubtitle(snap.artist)
                        }
                        if (snap.album.isNotBlank()) {
                            builder.setAlbumTitle(snap.album)
                        }
                        if (snap.durationMs > 0L && (base.durationMs == null || base.durationMs == 0L)) {
                            builder.setDurationMs(snap.durationMs)
                        }
                        if (!snap.coverUrl.isNullOrBlank() && base.artworkUri == null) {
                            builder.setArtworkUri(android.net.Uri.parse(snap.coverUrl))
                        }
                    }
                    if (art != null) {
                        builder.setArtworkData(art, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                    }
                    return builder.build()
                }

                override fun getAvailableCommands(): Player.Commands {
                    return super.getAvailableCommands().buildUpon()
                        .addAll(
                            Player.COMMAND_PLAY_PAUSE,
                            Player.COMMAND_STOP,
                            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                            Player.COMMAND_SEEK_TO_NEXT,
                            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                            Player.COMMAND_SEEK_TO_PREVIOUS,
                            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
                            Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
                            Player.COMMAND_GET_METADATA,
                        )
                        .build()
                }

                override fun isCommandAvailable(command: Int): Boolean {
                    return when (command) {
                        Player.COMMAND_PLAY_PAUSE,
                        Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                        Player.COMMAND_SEEK_TO_NEXT,
                        Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                        Player.COMMAND_SEEK_TO_PREVIOUS,
                        Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
                        -> currentMediaItem != null || OemPlaybackBridge.hasQueue || super.isCommandAvailable(command)
                        else -> super.isCommandAvailable(command)
                    }
                }

                override fun hasNextMediaItem(): Boolean = OemPlaybackBridge.hasQueue || super.hasNextMediaItem()

                override fun hasPreviousMediaItem(): Boolean = OemPlaybackBridge.hasQueue || super.hasPreviousMediaItem()

                override fun seekToNext() {
                    val handler = OemPlaybackBridge.onSkipNext
                    if (handler != null) mainHandler.post(handler) else super.seekToNext()
                }

                override fun seekToNextMediaItem() {
                    val handler = OemPlaybackBridge.onSkipNext
                    if (handler != null) mainHandler.post(handler) else super.seekToNextMediaItem()
                }

                override fun seekToPrevious() {
                    val handler = OemPlaybackBridge.onSkipPrevious
                    if (handler != null) mainHandler.post(handler) else super.seekToPrevious()
                }

                override fun seekToPreviousMediaItem() {
                    val handler = OemPlaybackBridge.onSkipPrevious
                    if (handler != null) mainHandler.post(handler) else super.seekToPreviousMediaItem()
                }
            }
            forwarding.addListener(object : Player.Listener {
                override fun onIsPlayingChanged(isPlaying: Boolean) {
                    if (isPlaying) PlayedAudioCache.played(exoPlayer.currentMediaItem?.localConfiguration?.customCacheKey)
                    emitStateBroadcast(forwarding, metaChanged = false)
                    mediaSession?.let { s ->
                        runCatching { onUpdateNotification(s, isPlaying || exoPlayer.playWhenReady) }
                    }
                }

                override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
                    val title = mediaMetadata.title?.toString().orEmpty()
                    val changed = title.isNotBlank() && title != lastTitle
                    if (changed) lastTitle = title
                    emitStateBroadcast(forwarding, metaChanged = changed)
                }

                override fun onPlaybackStateChanged(playbackState: Int) {
                    if (playbackState == Player.STATE_ENDED && OemPlaybackBridge.hasQueue) {
                        OemPlaybackBridge.isTransitioningTrack = true
                    }
                    if (playbackState == Player.STATE_READY || playbackState == Player.STATE_ENDED) {
                        emitStateBroadcast(forwarding, metaChanged = false)
                    }
                    if (playbackState == Player.STATE_READY && exoPlayer.playWhenReady) {
                        OemPlaybackBridge.isTransitioningTrack = false
                        mediaSession?.let { s -> runCatching { onUpdateNotification(s, true) } }
                    }
                }
            })
            return forwarding
        }

        var (exoPlayer, activeHolder) = createPlayer(activeSessions)
        var compatPlayer = bindPlayer(exoPlayer, activeHolder, activeSessions)
        OemPlaybackBridge.switchStream = switch@{ item, headers, current ->
            val session = mediaSession ?: return@switch false
            val original = exoPlayer
            val originalCompat = compatPlayer
            // 候选流使用独立会话注册表，即便在 STATE_BUFFERING 下同 URL 重试也绝不覆写原播放器会话。
            val candidateSessions = SegmentedSessionRegistry()
            val (candidate, candidateHolder) = createPlayer(candidateSessions, headers)
            val candidateUrl = item.localConfiguration?.uri?.toString()
            candidateHolder.url = candidateUrl
            val candidateSession = candidateUrl?.takeIf { dev.codaomni.shared.isStreamRoute(it) }?.let {
                candidateSessions.getOrCreate(it).also { s -> s.beginInitialRun() }
            }
            var committed = false
            // 候选流使用独立请求头，原播放器仍由通知、锁屏和前台共同控制。
            try {
                committed = prepareReplacement(
                    original = originalCompat,
                    candidate = candidate,
                    current = { current() && session === mediaSession && exoPlayer === original &&
                        original.currentMediaItem?.mediaId == item.mediaId },
                    prepareCandidate = { position, first ->
                        if (candidateSession != null) {
                            prepareSegmentedCandidate(
                                candidate = candidate,
                                item = item,
                                positionMs = position,
                                session = candidateSession,
                                createMediaSource = { sourceFactory(headers, candidateSessions).createMediaSource(it) },
                            )
                        } else {
                            if (first) {
                                candidate.setMediaSource(sourceFactory(headers, candidateSessions).createMediaSource(item), position)
                                candidate.prepare()
                            } else {
                                candidate.seekTo(position)
                            }
                            candidate.awaitReady()
                        }
                    },
                    activate = { resume ->
                        originalCompat.cancelPendingOperations()
                        val next = bindPlayer(candidate, candidateHolder, candidateSessions, headers)
                        if (candidateSession != null) {
                            next.adoptCommittedSession(candidateSession.manifestUrl, candidateSession)
                        }
                        session.setPlayer(next)
                        val previousSessions = activeSessions
                        exoPlayer = candidate
                        activeHolder = candidateHolder
                        activeSessions = candidateSessions
                        compatPlayer = next
                        previousSessions.clear()
                        runCatching { original.release() }
                        runCatching { candidate.playWhenReady = resume }
                    },
                )
                committed
            } finally {
                if (!committed) candidateSessions.clear()
            }
        }

        // 封面异步下载完成后，零中断原位更新当前 MediaItem 元数据并推送高清封面至系统 MediaSession / 锁屏 / 通知栏
        OemPlaybackBridge.onUpdateArtwork = { mediaId, bytes ->
            mainHandler.post {
                liveArtworkMediaId = mediaId
                liveArtworkBytes = bytes
                val curItem = exoPlayer.currentMediaItem
                if (curItem != null && curItem.mediaId == mediaId && exoPlayer.mediaItemCount > 0) {
                    val idx = exoPlayer.currentMediaItemIndex.coerceIn(0, exoPlayer.mediaItemCount - 1)
                    val mergedMeta = compatPlayer.mediaMetadata
                    val refreshedItem = curItem.buildUpon().setMediaMetadata(mergedMeta).build()
                    runCatching { exoPlayer.replaceMediaItem(idx, refreshedItem) }
                }
                val updated = compatPlayer.mediaMetadata
                compatPlayer.notifyMetadataChanged(updated)
                mediaSession?.let { s ->
                    runCatching { onUpdateNotification(s, s.player.playWhenReady || OemPlaybackBridge.isTransitioningTrack) }
                }
            }
        }

        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val sessionActivity = PendingIntent.getActivity(
            this,
            0,
            launchIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        // 向 vivo 原子随身听、ColorOS 流体云、澎湃妙播、鸿蒙播控/HiCar、Android Auto 与蓝牙设备提供真实可浏览队列与断点续播
        val libraryCallback = object : MediaLibrarySession.Callback {
            override fun onGetLibraryRoot(
                session: MediaLibrarySession,
                browser: MediaSession.ControllerInfo,
                params: LibraryParams?,
            ): ListenableFuture<LibraryResult<MediaItem>> {
                val root = MediaItem.Builder()
                    .setMediaId(ROOT_ID)
                    .setMediaMetadata(
                        MediaMetadata.Builder()
                            .setTitle("Coda-Omni")
                            .setIsBrowsable(true)
                            .setIsPlayable(false)
                            .setMediaType(MediaMetadata.MEDIA_TYPE_FOLDER_MIXED)
                            .build(),
                    )
                    .build()
                return Futures.immediateFuture(LibraryResult.ofItem(root, params))
            }

            override fun onGetChildren(
                session: MediaLibrarySession,
                browser: MediaSession.ControllerInfo,
                parentId: String,
                page: Int,
                pageSize: Int,
                params: LibraryParams?,
            ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
                val list = when (parentId) {
                    ROOT_ID -> {
                        val items = OemPlaybackBridge.browsableItems
                        if (items.isNotEmpty()) {
                            ImmutableList.copyOf(items.take(30))
                        } else {
                            val folder = MediaItem.Builder()
                                .setMediaId(RECENT_FOLDER_ID)
                                .setMediaMetadata(
                                    MediaMetadata.Builder()
                                        .setTitle("最近播放")
                                        .setIsBrowsable(true)
                                        .setIsPlayable(false)
                                        .setMediaType(MediaMetadata.MEDIA_TYPE_FOLDER_PLAYLISTS)
                                        .build(),
                                )
                                .build()
                            ImmutableList.of(folder)
                        }
                    }
                    RECENT_FOLDER_ID -> ImmutableList.copyOf(OemPlaybackBridge.browsableItems.take(30))
                    else -> ImmutableList.of()
                }
                return Futures.immediateFuture(LibraryResult.ofItemList(list, params))
            }

            override fun onPlaybackResumption(
                mediaSession: MediaSession,
                controller: MediaSession.ControllerInfo,
            ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
                val last = OemPlaybackBridge.lastPlayedItem
                    ?: OemPlaybackBridge.browsableItems.firstOrNull()
                val items = if (last != null) listOf(last) else emptyList()
                return Futures.immediateFuture(
                    MediaSession.MediaItemsWithStartPosition(items, 0, C.TIME_UNSET),
                )
            }
        }

        mediaSession = MediaLibrarySession.Builder(this, compatPlayer, libraryCallback)
            .setSessionActivity(sessionActivity)
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = mediaSession

    override fun onUpdateNotification(session: MediaSession, startInForegroundRequired: Boolean) {
        // 息屏自动切歌解析音源期间维持前台服务态，防止 Android 14/15 与 OriginOS 在曲间降级后台导致锁屏卡片消失
        super.onUpdateNotification(session, startInForegroundRequired || OemPlaybackBridge.isTransitioningTrack)
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0 || player.playbackState == Player.STATE_ENDED) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        OemPlaybackBridge.switchStream = null
        OemPlaybackBridge.onUpdateArtwork = null
        serviceScope.cancel()
        activeSessions.clear()
        mediaSession?.run {
            player.currentMediaItem?.localConfiguration?.uri?.toString()?.let {
                dev.codaomni.shared.releaseLocalStream(it)
            }
            player.release()
            release()
        }
        mediaSession = null
        PlayedAudioCache.cancel()
        super.onDestroy()
    }

    private fun ensurePlaybackNotificationChannel() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = getSystemService(NotificationManager::class.java) ?: return
        runCatching { nm.deleteNotificationChannel(LEGACY_PLAYBACK_CHANNEL_ID) }
        if (nm.getNotificationChannel(PLAYBACK_CHANNEL_ID) != null) return
        // 使用 IMPORTANCE_DEFAULT + 静音无震动 + VISIBILITY_PUBLIC，防止 OriginOS / ColorOS / HyperOS 将 IMPORTANCE_LOW 折叠导致锁屏不展示媒体卡片
        val channel = NotificationChannel(
            PLAYBACK_CHANNEL_ID,
            "音乐播放控制",
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply {
            description = "用于锁屏音乐卡片、系统控制中心、蓝牙车机及状态栏播控展示"
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            setSound(null, null)
            enableVibration(false)
            enableLights(false)
            setShowBadge(false)
        }
        nm.createNotificationChannel(channel)
    }

    private fun emitStateBroadcast(player: Player, metaChanged: Boolean) {
        val meta = player.mediaMetadata
        val title = meta.title?.toString().orEmpty()
        val artist = meta.artist?.toString().orEmpty()
        val album = meta.albumTitle?.toString().orEmpty()
        OemMediaCompat.broadcastPlaybackState(
            context = this,
            trackId = player.currentMediaItem?.mediaId.orEmpty(),
            title = title,
            artist = artist,
            album = album,
            isPlaying = player.isPlaying,
            positionMs = player.currentPosition.coerceAtLeast(0L),
            durationMs = player.duration.coerceAtLeast(0L),
            metaChanged = metaChanged,
        )
    }
}
