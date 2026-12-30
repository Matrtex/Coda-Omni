// Android 端插件通用本地临时音频 Blob 存储：支持分块落盘、配额 LRU 回收与宿主销毁清理（平台无关）。

package dev.codaomni.shared

import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

internal class PluginMediaStore(
    pluginId: String,
    baseDir: File,
) {
    private data class StagingEntry(
        val file: File,
        val mimeType: String,
        var size: Long,
        var updatedAtMs: Long,
    )

    private data class ReadyEntry(
        val file: File,
        val mimeType: String,
        val size: Long,
        var lastAccessedMs: Long,
        val expiresAtMs: Long,
    )

    private val lock = Any()
    private val safePluginDirName = pluginId.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "plugin" }
    private val rootDir = File(File(baseDir, "plugin-media"), safePluginDirName).apply { mkdirs() }
    private val staging = linkedMapOf<String, StagingEntry>()
    private val ready = linkedMapOf<String, ReadyEntry>()

    private val streams = mutableMapOf<String, SegmentedPlayback>()

    fun takePart(url: String): File = synchronized(lock) {
        val entry = ready.entries.firstOrNull { it.value.file.toURI().toString() == url }
            ?: error("分片不属于当前插件")
        val file = entry.value.file
        require(file.isFile && file.canonicalFile == File(rootDir.canonicalFile, file.name))
        require(!java.nio.file.Files.isSymbolicLink(file.toPath()) && file.length() == entry.value.size)
        ready.remove(entry.key)
        file
    }

    fun publish(host: QuickJsPluginHost, args: JSONObject): JSONObject = synchronized(streams) {
        host.checkCurrent()
        val d = args.getJSONObject("descriptor")
        val stream = SegmentedPlayback(host, this, host.plugin.sourceId, args.get("moduleId") as String, d)
        require(streams.size < 8 && stream.id !in streams)
        val receipt = stream.publish()
        streams[stream.id] = stream
        receipt
    }

    fun forget(stream: SegmentedPlayback) = synchronized(streams) {
        streams.values.remove(stream)
    }

    fun closeStreams() {
        val closing = synchronized(streams) { streams.values.toList().also { streams.clear() } }
        closing.forEach { it.close() }
    }

    fun handleSyncOp(op: String, p: JSONObject): Any? = when (op) {
        "media_blob_create" -> create(
            mimeType = p.optString("mimeType").ifBlank { null },
            ext = p.optString("ext").ifBlank { null },
        )
        "media_blob_append" -> {
            val handle = p.optString("handle")
            val bytes = PluginCryptoOps.decodeHostBytes(p.opt("data"))
            JSONObject().put("size", append(handle, bytes))
        }
        "media_blob_finish" -> finish(p.optString("handle"))
        "media_blob_discard" -> discard(p.optString("handle"))
        else -> null
    }

    fun create(mimeType: String?, ext: String?): String = synchronized(lock) {
        val now = System.currentTimeMillis()
        gcLocked(now)
        require(staging.size < MAX_STAGING) { "当前插件未提交的音频 Blob 数量已达上限" }
        val safeExt = sanitizeExt(ext, mimeType)
        val normMime = normalizeMime(mimeType, safeExt)
        val id = UUID.randomUUID().toString().replace("-", "")
        val file = File(rootDir, "$id.$safeExt")
        file.parentFile?.mkdirs()
        file.writeBytes(ByteArray(0))
        staging[id] = StagingEntry(file = file, mimeType = normMime, size = 0L, updatedAtMs = now)
        id
    }

    fun append(handle: String, chunk: ByteArray): Long = synchronized(lock) {
        val now = System.currentTimeMillis()
        val entry = staging[handle] ?: throw IllegalArgumentException("音频 Blob 句柄不存在或已提交")
        val nextSize = entry.size + chunk.size.toLong()
        require(nextSize <= MAX_SINGLE_BLOB_BYTES) { "单个音频 Blob 超过上限 ($MAX_SINGLE_BLOB_BYTES 字节)" }
        if (chunk.isNotEmpty()) {
            FileOutputStream(entry.file, true).use { it.write(chunk) }
        }
        entry.size = nextSize
        entry.updatedAtMs = now
        gcLocked(now)
        nextSize
    }

    fun finish(handle: String): JSONObject = synchronized(lock) {
        val now = System.currentTimeMillis()
        val entry = staging.remove(handle) ?: throw IllegalArgumentException("音频 Blob 句柄不存在或已提交")
        if (entry.size <= 0L) {
            runCatching { entry.file.delete() }
            throw IllegalArgumentException("音频 Blob 内容为空")
        }
        ready[handle] = ReadyEntry(
            file = entry.file,
            mimeType = entry.mimeType,
            size = entry.size,
            lastAccessedMs = now,
            expiresAtMs = now + READY_TTL_MS,
        )
        gcLocked(now)
        JSONObject()
            .put("url", entry.file.toURI().toString())
            .put("mimeType", entry.mimeType)
            .put("size", entry.size)
    }

    fun discard(handle: String): Boolean = synchronized(lock) {
        val s = staging.remove(handle)
        if (s != null) {
            runCatching { s.file.delete() }
            return@synchronized true
        }
        val r = ready.remove(handle)
        if (r != null) {
            runCatching { r.file.delete() }
            return@synchronized true
        }
        false
    }

    fun close() = synchronized(lock) {
        staging.values.forEach { runCatching { it.file.delete() } }
        staging.clear()
        ready.values.forEach { runCatching { it.file.delete() } }
        ready.clear()
    }

    private fun gcLocked(now: Long) {
        val staleStaging = staging.entries.filter { now - it.value.updatedAtMs >= STAGING_TTL_MS }.map { it.key }
        staleStaging.forEach { k -> staging.remove(k)?.let { runCatching { it.file.delete() } } }
        val expiredReady = ready.entries.filter { it.value.expiresAtMs <= now || !it.value.file.isFile }.map { it.key }
        expiredReady.forEach { k -> ready.remove(k)?.let { runCatching { it.file.delete() } } }
        var total = ready.values.sumOf { it.size } + staging.values.sumOf { it.size }
        while (total > MAX_TOTAL_BLOB_BYTES) {
            val oldest = ready.entries.minByOrNull { it.value.lastAccessedMs }?.key ?: break
            val removed = ready.remove(oldest) ?: break
            total = (total - removed.size).coerceAtLeast(0L)
            runCatching { removed.file.delete() }
        }
    }

    companion object {
        private const val MAX_SINGLE_BLOB_BYTES = 64L * 1024L * 1024L
        private const val MAX_TOTAL_BLOB_BYTES = 128L * 1024L * 1024L
        private const val MAX_STAGING = 16
        private const val STAGING_TTL_MS = 5L * 60L * 1000L
        private const val READY_TTL_MS = 30L * 60L * 1000L

        private fun sanitizeExt(ext: String?, mimeType: String?): String {
            val clean = ext.orEmpty().trim().trimStart('.').lowercase()
            return when (clean) {
                "m4a", "mp4", "mp3", "flac", "ogg", "opus", "wav", "aac" -> clean
                else -> {
                    val m = mimeType.orEmpty().trim().lowercase()
                    when {
                        "mpeg" in m -> "mp3"
                        "flac" in m -> "flac"
                        "ogg" in m -> "ogg"
                        "opus" in m -> "opus"
                        "wav" in m -> "wav"
                        "aac" in m -> "aac"
                        else -> "m4a"
                    }
                }
            }
        }

        private fun normalizeMime(mimeType: String?, ext: String): String {
            val clean = mimeType.orEmpty().substringBefore(';').trim().lowercase()
            return when (clean) {
                "audio/mp4", "audio/x-m4a", "audio/m4a", "audio/x-m4p" -> "audio/mp4"
                "audio/mpeg", "audio/mp3" -> "audio/mpeg"
                "audio/flac", "audio/x-flac" -> "audio/flac"
                "audio/ogg" -> "audio/ogg"
                "audio/opus" -> "audio/opus"
                "audio/wav", "audio/x-wav" -> "audio/wav"
                "audio/aac" -> "audio/aac"
                else -> when (ext) {
                    "mp3" -> "audio/mpeg"
                    "flac" -> "audio/flac"
                    "ogg" -> "audio/ogg"
                    "opus" -> "audio/opus"
                    "wav" -> "audio/wav"
                    "aac" -> "audio/aac"
                    else -> "audio/mp4"
                }
            }
        }
    }
}
