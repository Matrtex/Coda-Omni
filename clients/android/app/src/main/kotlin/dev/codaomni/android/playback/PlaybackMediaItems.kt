// 构建 Android 系统媒体会话使用的队列摘要与单曲元数据。

package dev.codaomni.android.playback

import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import dev.codaomni.shared.SongModel

internal const val EXTRA_TRACK_REQUEST_GEN = "coda.requestGen"

internal fun syncOemBrowsableQueue(tracks: List<SongModel>) {
    OemPlaybackBridge.hasQueue = tracks.size > 1
    OemPlaybackBridge.browsableItems = tracks.take(30).map { track ->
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

@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
internal fun buildMediaItem(
    song: SongModel,
    playUri: Uri,
    coverBytes: ByteArray?,
    mimeType: String? = null,
    cacheToken: String? = null,
    requestGen: Long = -1L,
): MediaItem {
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
    if (requestGen >= 0L) {
        metaBuilder.setExtras(Bundle().apply { putLong(EXTRA_TRACK_REQUEST_GEN, requestGen) })
    }
    return MediaItem.Builder()
        .setMediaId(song.songKey)
        .setUri(playUri)
        .setMimeType(mimeType)
        .setCustomCacheKey(cacheToken)
        .setMediaMetadata(metaBuilder.build())
        .build()
}
