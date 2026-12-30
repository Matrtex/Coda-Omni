// 每个 HLS 媒体源固定自己的票据，清单、初始化段与后续所有读取共用同一校验。
package dev.codaomni.android.playback

import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import dev.codaomni.shared.isStreamRoute
import dev.codaomni.shared.openStreamResource
import java.io.EOFException
import java.io.InputStream
import java.net.HttpURLConnection

@OptIn(UnstableApi::class)
internal class StreamSourceFactory(private val ordinary: MediaSource.Factory) : MediaSource.Factory by ordinary {
    override fun createMediaSource(mediaItem: MediaItem): MediaSource {
        val manifest = mediaItem.localConfiguration?.uri.toString()
        if (!isStreamRoute(manifest)) return ordinary.createMediaSource(mediaItem)
        return HlsMediaSource.Factory(androidx.media3.datasource.DataSource.Factory { TicketSource(manifest) })
            .createMediaSource(mediaItem)
    }
}

@OptIn(UnstableApi::class)
private class TicketSource(private val manifest: String) : BaseDataSource(true) {
    private var connection: HttpURLConnection? = null
    private var input: InputStream? = null
    private var uri: Uri? = null
    private var remaining = 0L
    private var firstPart = false

    override fun getUri() = uri

    override fun open(dataSpec: DataSpec): Long {
        transferInitializing(dataSpec)
        val conn = openStreamResource(manifest, dataSpec.uri.toString(), dataSpec.position)
        connection = conn
        val stream = conn.inputStream
        input = stream
        var skip = if (conn.responseCode == 200) dataSpec.position else 0L
        remaining = conn.contentLengthLong - skip
        if (remaining < 0) throw EOFException()
        if (dataSpec.length != C.LENGTH_UNSET.toLong()) remaining = minOf(remaining, dataSpec.length)
        while (skip > 0) {
            val n = stream.skip(skip)
            if (n <= 0) throw EOFException()
            skip -= n
        }
        uri = dataSpec.uri
        firstPart = dataSpec.uri.path?.endsWith("/seg/0.m4s") == true
        transferStarted(dataSpec)
        return remaining
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (remaining == 0L) return C.RESULT_END_OF_INPUT
        val n = requireNotNull(input).read(buffer, offset, minOf(length, remaining.toInt()))
        if (n < 0) throw EOFException()
        if (firstPart && n > 0) {
            firstPart = false
            SegmentTiming.part()
        }
        remaining -= n
        bytesTransferred(n)
        return n
    }

    override fun close() {
        try {
            input?.close()
        } finally {
            input = null
            connection?.disconnect()
            connection = null
            if (uri != null) transferEnded()
            uri = null
        }
    }
}
