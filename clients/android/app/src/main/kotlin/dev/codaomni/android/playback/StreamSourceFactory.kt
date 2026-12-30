// 每个 HLS 媒体源固定自己的票据，清单、初始化段与后续所有读取共用同一校验与有界错误重试策略。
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
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import dev.codaomni.shared.PlaybackReason
import dev.codaomni.shared.PlaybackStage
import dev.codaomni.shared.SegmentTimeline
import dev.codaomni.shared.StreamResourceException
import dev.codaomni.shared.isStreamRoute
import dev.codaomni.shared.openStreamResource
import dev.codaomni.shared.readInitSampleRate
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.SocketTimeoutException

private val segmentPathRegex = Regex(".*/seg/([0-9]+)\\.m4s")
private const val MAX_INIT_BUFFER_BYTES = 4 * 1024 * 1024L

@OptIn(UnstableApi::class)
internal class SegmentLoadErrorPolicy(
    private val maxTransientRetries: Int = MAX_TRANSIENT_RETRIES,
    private val baseRetryDelayMs: Long = BASE_RETRY_DELAY_MS,
) : DefaultLoadErrorHandlingPolicy(maxTransientRetries) {
    override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
        val resource = findStreamResourceException(loadErrorInfo.exception)
        if (resource != null) {
            if (!resource.retryable || loadErrorInfo.errorCount > maxTransientRetries) return C.TIME_UNSET
            return baseRetryDelayMs * loadErrorInfo.errorCount
        }
        if (loadErrorInfo.errorCount > maxTransientRetries) return C.TIME_UNSET
        return super.getRetryDelayMsFor(loadErrorInfo)
    }

    override fun getMinimumLoadableRetryCount(dataType: Int): Int = maxTransientRetries

    companion object {
        const val MAX_TRANSIENT_RETRIES = 2
        const val BASE_RETRY_DELAY_MS = 150L
    }
}

@OptIn(UnstableApi::class)
internal class StreamSourceFactory(
    private val ordinary: MediaSource.Factory,
    private val sessions: SegmentedSessionRegistry = SegmentedSessionRegistry(),
    private val errorPolicy: LoadErrorHandlingPolicy = SegmentLoadErrorPolicy(),
) : MediaSource.Factory by ordinary {
    override fun createMediaSource(mediaItem: MediaItem): MediaSource {
        val manifest = mediaItem.localConfiguration?.uri?.toString().orEmpty()
        if (!isStreamRoute(manifest)) return ordinary.createMediaSource(mediaItem)
        val session = sessions.getOrCreate(manifest)
        return HlsMediaSource.Factory(androidx.media3.datasource.DataSource.Factory { TicketSource(manifest, session) })
            .setLoadErrorHandlingPolicy(errorPolicy)
            .createMediaSource(mediaItem)
    }
}

@OptIn(UnstableApi::class)
internal class TicketSource(
    private val manifest: String,
    private val session: SegmentedStreamSession? = null,
) : BaseDataSource(true) {
    private var connection: HttpURLConnection? = null
    private var input: InputStream? = null
    private var uri: Uri? = null
    private var remaining = 0L
    private var firstPart = false
    private var isManifestRequest = false
    private var isInitRequest = false
    private var fullSegmentIndex: Int? = null
    private var capture: ByteArrayOutputStream? = null

    override fun getUri() = uri

    private fun fail(ex: StreamResourceException): Nothing {
        session?.recordFailure(ex)
        throw ex
    }

    override fun open(dataSpec: DataSpec): Long {
        transferInitializing(dataSpec)
        val requestUri = dataSpec.uri.toString()
        val conn = try {
            openStreamResource(manifest, requestUri, dataSpec.position)
        } catch (e: StreamResourceException) {
            fail(e)
        }
        connection = conn
        val stream = try {
            conn.inputStream
        } catch (_: SocketTimeoutException) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Timeout, "分段读取超时", retryable = true))
        } catch (_: IOException) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Request, "无法打开分段流", retryable = true))
        }
        input = stream
        var skip = if (conn.responseCode == 200) dataSpec.position else 0L
        remaining = conn.contentLengthLong - skip
        if (remaining < 0) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "分段读取不完整", retryable = false))
        }
        val unbounded = dataSpec.length == C.LENGTH_UNSET.toLong()
        if (!unbounded) remaining = minOf(remaining, dataSpec.length)
        while (skip > 0) {
            val n = try {
                stream.skip(skip)
            } catch (_: SocketTimeoutException) {
                fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Timeout, "分段读取超时", retryable = true))
            } catch (_: IOException) {
                fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "分段读取中断", retryable = true))
            }
            if (n <= 0) {
                fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "分段读取不完整", retryable = false))
            }
            skip -= n
        }
        uri = dataSpec.uri
        val path = dataSpec.uri.path.orEmpty()
        firstPart = path.endsWith("/seg/0.m4s")
        isManifestRequest = requestUri == manifest && dataSpec.position == 0L && unbounded
        isInitRequest = path.endsWith("/init.mp4") && dataSpec.position == 0L && unbounded && remaining <= MAX_INIT_BUFFER_BYTES
        fullSegmentIndex = if (dataSpec.position == 0L && unbounded) {
            segmentPathRegex.matchEntire(path)?.groupValues?.get(1)?.toIntOrNull()
        } else null
        capture = if (isManifestRequest || isInitRequest) ByteArrayOutputStream(remaining.toInt().coerceAtLeast(256)) else null
        transferStarted(dataSpec)
        return remaining
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (remaining == 0L) return C.RESULT_END_OF_INPUT
        val n = try {
            requireNotNull(input).read(buffer, offset, minOf(length.toLong(), remaining).toInt())
        } catch (_: SocketTimeoutException) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.Timeout, "分段读取超时", retryable = true))
        } catch (_: IOException) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "分段读取中断", retryable = true))
        }
        if (n < 0) {
            fail(StreamResourceException(PlaybackStage.Fetch, PlaybackReason.ShortRead, "分段读取不完整", retryable = true))
        }
        if (firstPart && n > 0) {
            firstPart = false
            SegmentTiming.part()
        }
        if (n > 0) {
            capture?.write(buffer, offset, n)
            remaining -= n.toLong()
            bytesTransferred(n)
            if (remaining == 0L) {
                onResourceCompleted()
            }
        }
        return n
    }

    private fun onResourceCompleted() {
        val data = capture?.toByteArray()
        capture = null
        if (isManifestRequest && data != null) {
            val parsed = SegmentTimeline.parseHlsPlaylist(String(data, Charsets.UTF_8))
                ?: fail(StreamResourceException(PlaybackStage.Init, PlaybackReason.InvalidManifest, "分段清单无效", retryable = false))
            session?.onManifestLoaded(parsed)
        } else if (isInitRequest && data != null) {
            session?.onInitSampleRate(readInitSampleRate(data))
        } else {
            fullSegmentIndex?.let { session?.onSegmentReadComplete(it) }
        }
    }

    override fun close() {
        try {
            input?.close()
        } finally {
            input = null
            connection?.disconnect()
            connection = null
            capture = null
            if (uri != null) transferEnded()
            uri = null
        }
    }
}
