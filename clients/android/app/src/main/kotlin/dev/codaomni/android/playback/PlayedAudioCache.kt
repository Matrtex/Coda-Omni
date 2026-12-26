// 已播放音频缓存：凭本次解析许可读取，完整响应和实际播放两者均确认后才发布。
package dev.codaomni.android.playback

import android.content.Context
import android.content.SharedPreferences
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import dev.codaomni.android.storage.MediaDiskCache
import dev.codaomni.android.storage.cacheId
import dev.codaomni.shared.ResolvedAudioModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.io.File
import java.io.FileInputStream
import java.util.UUID

internal fun audioKey(origin: String, epoch: String, song: SongModel, audio: ResolvedAudioModel): String? {
    if (!audio.cacheAllowed || audio.isTrial || audio.unavailable || audio.qualityId.isBlank() ||
        audio.cacheAccountScope.isBlank() || song.id.isBlank() || song.sourceId.isBlank() ||
        !song.localUri.isNullOrBlank() || audio.url == song.previewUrl ||
        !audio.url.startsWith("https://", true) && !audio.url.startsWith("http://", true)
    ) return null
    return cacheId(origin, epoch, song.sourceId, audio.cacheAccountScope, song.id, audio.qualityId)
}

internal fun completeResponse(length: Long, headers: Map<String, List<String>>): Boolean {
    fun values(field: String) = headers.entries.firstOrNull { it.key.equals(field, true) }?.value.orEmpty()
    return length > 0 && values("Content-Range").isEmpty() &&
        values("Content-Length").singleOrNull()?.toLongOrNull() == length &&
        values("Cache-Control").none { it.contains("no-store", true) || it.contains("no-cache", true) } &&
        values("Content-Type").none { it.contains("mpegurl", true) || it.contains("dash+xml", true) }
}

internal object PlayedAudioCache {
    private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private lateinit var prefs: SharedPreferences
    lateinit var disk: MediaDiskCache
        private set
    val levels = listOf(256, 512, 1024, 2048)
    val limit get() = prefs.getInt("limit", 512)
    val enabled get() = prefs.getBoolean("enabled", true)
    val epoch get() = prefs.getString("namespace", "initial").orEmpty()

    @Synchronized
    fun initialize(context: Context) {
        if (::disk.isInitialized) return
        prefs = context.getSharedPreferences("played_audio", Context.MODE_PRIVATE)
        disk = MediaDiskCache(File(context.cacheDir, "played"), limit.toLong() shl 20)
    }

    fun resize(mb: Int): Long {
        require(mb in levels)
        prefs.edit().putInt("limit", mb).apply()
        return disk.resize(mb.toLong() shl 20)
    }

    fun setEnabled(value: Boolean) {
        prefs.edit().putBoolean("enabled", value).apply()
        if (!value) cancel()
    }

    fun invalidate() {
        prefs.edit().putString("namespace", UUID.randomUUID().toString()).apply()
        cancel()
    }

    class Session(val key: String, val url: String) {
        val token = UUID.randomUUID().toString()
        var played = false
        var finished: MediaDiskCache.Entry? = null
    }

    @Volatile private var current: Session? = null

    @Synchronized
    fun cancel() {
        current?.finished?.let { io.launch { it.abort() } }
        current = null
    }

    @Synchronized
    fun register(key: String?, url: String): String? {
        cancel()
        if (!enabled || key == null) return null
        val session = Session(key, url)
        current = session
        return session.token
    }

    fun match(token: String?, url: String) = current?.takeIf { it.token == token && it.url == url && enabled }

    @Synchronized
    fun played(token: String?) {
        val session = current?.takeIf { it.token == token } ?: return
        session.played = true
        session.finished?.let { entry ->
            session.finished = null
            io.launch { finish(session, entry) }
        }
    }

    fun finish(session: Session, entry: MediaDiskCache.Entry) {
        synchronized(this) {
            if (session !== current || !enabled) return entry.abort()
            if (!session.played) {
                session.finished?.abort()
                session.finished = entry
                return
            }
        }
        runCatching { entry.publish() }.onFailure { entry.abort() }
    }
}

@OptIn(UnstableApi::class)
internal class PlayedAudioSource(private val upstream: DataSource) : DataSource by upstream {
    private var hit: FileInputStream? = null
    private var remaining = 0L
    private var writer: MediaDiskCache.Entry? = null
    private var session: PlayedAudioCache.Session? = null

    override fun open(dataSpec: DataSpec): Long {
        val eligible = PlayedAudioCache.match(dataSpec.key, dataSpec.uri.toString())
        session = eligible
        if (eligible != null) {
            val file = runCatching { PlayedAudioCache.disk.open(eligible.key) }.getOrNull()
            if (file != null) {
                val available = file.channel.size() - dataSpec.position
                if (available > 0 && (dataSpec.length == C.LENGTH_UNSET.toLong() || dataSpec.length <= available)) {
                    remaining = if (dataSpec.length > 0) dataSpec.length else available
                    file.channel.position(dataSpec.position)
                    hit = file
                    return remaining
                }
                file.close()
            }
        }
        val length = upstream.open(dataSpec)
        if (eligible != null && dataSpec.position == 0L && dataSpec.length == C.LENGTH_UNSET.toLong() &&
            completeResponse(length, upstream.responseHeaders)
        ) {
            remaining = length
            writer = runCatching { PlayedAudioCache.disk.begin(eligible.key, length) }.getOrNull()
        }
        return length
    }

    override fun getUri() = if (hit == null) upstream.uri else session?.url?.let(android.net.Uri::parse)

    override fun getResponseHeaders() = if (hit == null) upstream.responseHeaders else emptyMap()

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        hit?.let { input ->
            if (length == 0) return 0
            if (remaining == 0L) return C.RESULT_END_OF_INPUT
            val read = input.read(buffer, offset, minOf(length.toLong(), remaining).toInt())
            if (read > 0) remaining -= read
            return read
        }
        val read = upstream.read(buffer, offset, length)
        writer?.let { entry ->
            try {
                if (read > 0) {
                    entry.append(buffer, offset, read)
                    remaining -= read
                }
                if (read == C.RESULT_END_OF_INPUT || remaining == 0L) {
                    writer = null
                    if (entry.seal()) PlayedAudioCache.finish(checkNotNull(session), entry) else entry.abort()
                }
            } catch (_: Exception) {
                writer = null
                entry.abort()
            }
        }
        return read
    }

    override fun close() {
        writer?.abort()
        writer = null
        session = null
        val file = hit
        hit = null
        if (file != null) file.close() else upstream.close()
    }
}
