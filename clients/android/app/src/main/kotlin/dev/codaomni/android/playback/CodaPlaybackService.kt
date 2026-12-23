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
import java.util.concurrent.CopyOnWriteArrayList

@OptIn(UnstableApi::class)
class CodaPlaybackService : MediaLibraryService() {
    companion object {
        private const val LEGACY_PLAYBACK_CHANNEL_ID = "coda_omni_media_playback"
        private const val PLAYBACK_CHANNEL_ID = "coda_omni_media_playback_v2"
        private const val ROOT_ID = "coda_omni_root"
        private const val RECENT_FOLDER_ID = "coda_omni_recent"
        private const val DEFAULT_AUDIO_UA =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"
    }

    private var mediaSession: MediaLibrarySession? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private var lastTitle: String = ""
    @Volatile
    private var liveArtworkMediaId: String = ""
    @Volatile
    private var liveArtworkBytes: ByteArray? = null

    override fun onCreate() {
        super.onCreate()
        ensurePlaybackNotificationChannel()
        val defaultProvider = DefaultMediaNotificationProvider.Builder(this)
            .setChannelId(PLAYBACK_CHANNEL_ID)
            .build()
            .apply { setSmallIcon(R.drawable.ic_stat_coda_music) }
        val notifProvider = object : MediaNotification.Provider {
            override fun createNotification(
                mediaSession: MediaSession,
                customLayout: ImmutableList<CommandButton>,
                actionFactory: MediaNotification.ActionFactory,
                onNotificationChangedCallback: MediaNotification.Provider.Callback,
            ): MediaNotification {
                val base = defaultProvider.createNotification(
                    mediaSession,
                    customLayout,
                    actionFactory,
                    onNotificationChangedCallback,
                )
                base.notification.visibility = Notification.VISIBILITY_PUBLIC
                base.notification.category = NotificationCompat.CATEGORY_TRANSPORT
                if (mediaSession.player.isPlaying) {
                    base.notification.flags = base.notification.flags or Notification.FLAG_ONGOING_EVENT
                }
                return base
            }

            override fun handleCustomCommand(session: MediaSession, action: String, extras: Bundle): Boolean {
                return defaultProvider.handleCustomCommand(session, action, extras)
            }
        }
        setMediaNotificationProvider(notifProvider)

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        // 支持动态注入每首音轨的 HTTP 请求头（如 B 站 DASH 音频流 Referer + User-Agent），同时兼容本地 content:// 与 file:// 音频
        val baseHttpFactory = DefaultHttpDataSource.Factory()
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(10_000)
            .setReadTimeoutMs(15_000)
            .setUserAgent(DEFAULT_AUDIO_UA)
        val dynamicHttpFactory = DataSource.Factory {
            val ds = baseHttpFactory.createDataSource()
            OemPlaybackBridge.currentAudioHeaders.forEach { (k, v) ->
                if (k.isNotBlank() && v.isNotBlank()) ds.setRequestProperty(k, v)
            }
            ds
        }
        val mediaSourceFactory = DefaultMediaSourceFactory(DefaultDataSource.Factory(this, dynamicHttpFactory))

        val exoPlayer = ExoPlayer.Builder(this)
            .setMediaSourceFactory(mediaSourceFactory)
            .setAudioAttributes(audioAttributes, true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()

        val sessionListeners = CopyOnWriteArrayList<Player.Listener>()

        exoPlayer.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                emitStateBroadcast(exoPlayer, metaChanged = false)
            }

            override fun onMediaMetadataChanged(mediaMetadata: MediaMetadata) {
                val title = mediaMetadata.title?.toString().orEmpty()
                val changed = title.isNotBlank() && title != lastTitle
                if (changed) lastTitle = title
                emitStateBroadcast(exoPlayer, metaChanged = changed)
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_READY || playbackState == Player.STATE_ENDED) {
                    emitStateBroadcast(exoPlayer, metaChanged = false)
                }
            }
        })

        // 通过 ForwardingPlayer 显式暴露切歌能力与动态封面字节热更新（零音频卡顿推送封面至全厂商灵动岛与锁屏）
        val compatPlayer = object : ForwardingPlayer(exoPlayer) {
            override fun addListener(listener: Player.Listener) {
                sessionListeners.addIfAbsent(listener)
                super.addListener(listener)
            }

            override fun removeListener(listener: Player.Listener) {
                sessionListeners.remove(listener)
                super.removeListener(listener)
            }

            override fun getMediaMetadata(): MediaMetadata {
                val base = super.getMediaMetadata()
                val curId = currentMediaItem?.mediaId.orEmpty()
                val art = liveArtworkBytes
                if (base.artworkData == null && art != null && curId.isNotEmpty() && curId == liveArtworkMediaId) {
                    return base.buildUpon()
                        .setArtworkData(art, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                        .build()
                }
                return base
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
                    Player.COMMAND_SEEK_TO_NEXT,
                    Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                    Player.COMMAND_SEEK_TO_PREVIOUS,
                    Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
                    -> OemPlaybackBridge.hasQueue || super.isCommandAvailable(command)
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

        // 封面异步下载完成后，零中断热推送高清字节封面至系统 MediaSession / 锁屏 / 通知栏 / 蓝牙车机并主动刷新媒体通知
        OemPlaybackBridge.onUpdateArtwork = { mediaId, bytes ->
            mainHandler.post {
                liveArtworkMediaId = mediaId
                liveArtworkBytes = bytes
                val updated = compatPlayer.mediaMetadata
                sessionListeners.forEach { l -> runCatching { l.onMediaMetadataChanged(updated) } }
                mediaSession?.let { s ->
                    runCatching { onUpdateNotification(s, s.player.playWhenReady) }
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

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0 || player.playbackState == Player.STATE_ENDED) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        OemPlaybackBridge.onUpdateArtwork = null
        mediaSession?.run {
            player.release()
            release()
        }
        mediaSession = null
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
