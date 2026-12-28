// 全端统一版本化歌单 JSON（v1）编解码、旧版 WPF/Web/Android 兼容、冲突合并与敏感信息/坏文件保护。
package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.InputStream
import java.util.UUID

data class LocalPlaylist(
    val title: String,
    val songs: List<SongModel> = emptyList(),
    val id: String = UUID.randomUUID().toString(),
    val createdAt: Long = System.currentTimeMillis(),
    val updatedAt: Long = createdAt,
    val description: String = "",
    val coverUrl: String? = null,
) {
    fun update(rows: List<SongModel>) = copy(songs = rows.distinctBy { it.songKey }, updatedAt = System.currentTimeMillis())
}

fun <T> List<T>.moved(from: Int, to: Int): List<T> {
    if (from !in indices || to !in indices || from == to) return this
    return toMutableList().apply { add(to, removeAt(from)) }
}

fun mergePlaylists(existing: List<LocalPlaylist>, incoming: List<LocalPlaylist>): List<LocalPlaylist> {
    val result = existing.toMutableList()
    for (list in incoming) {
        var index = result.indexOfFirst { it.id.isNotBlank() && it.id == list.id }
        if (index < 0) index = result.indexOfFirst { it.title.trim().equals(list.title.trim(), true) }
        if (index < 0) {
            result.add(list.copy(songs = list.songs.distinctBy { it.songKey }))
        } else {
            val old = result[index]
            val merged = (old.songs + list.songs).distinctBy { it.songKey }
            val nextDesc = old.description.ifBlank { list.description }
            val nextCover = old.coverUrl?.takeIf { it.isNotBlank() } ?: list.coverUrl
            if (merged.size > old.songs.size || nextDesc != old.description || nextCover != old.coverUrl) {
                result[index] = old.copy(
                    songs = merged,
                    description = nextDesc,
                    coverUrl = nextCover,
                    updatedAt = System.currentTimeMillis(),
                )
            }
        }
    }
    return result
}

object PlaylistJson {
    const val SCHEMA = "coda-omni.playlist-exchange"
    const val SCHEMA_VERSION = 1
    private const val MAX_BYTES = 16 * 1024 * 1024
    private const val MAX_DEPTH = 64

    private val SENSITIVE_KEYS = setOf(
        "cookie", "cookies", "setcookie", "authorization", "auth", "bearer", "credential",
        "credentials", "password", "passwd", "secret", "session", "sessionid", "headers",
        "ticket", "token", "accesstoken", "refreshtoken", "authtoken", "csrftoken", "apikey",
        "privatekey", "proxypassword", "proxyusername", "url", "audiourl", "streamurl",
        "playurl", "proxiedurl", "audio", "audiodata", "audiobase64", "blob", "bytes",
        "encryption", "localpath", "localuri", "locallrcpath", "filepath", "path",
    )

    private fun isSensitiveKey(key: String): Boolean {
        val norm = key.filter { it.isLetterOrDigit() }.lowercase()
        return norm in SENSITIVE_KEYS ||
            norm.endsWith("cookie") ||
            norm.endsWith("cookies") ||
            norm.endsWith("password") ||
            norm.endsWith("secret") ||
            norm.endsWith("accesstoken") ||
            norm.endsWith("refreshtoken")
    }

    private fun isSensitiveValue(value: String): Boolean {
        val lower = value.lowercase()
        return "bearer " in lower ||
            "ticket=" in lower ||
            "cookie=" in lower ||
            "access_token=" in lower ||
            "authorization=" in lower ||
            lower.startsWith("data:audio/") ||
            lower.startsWith("file://") ||
            lower.startsWith("content://")
    }

    private fun cleanText(raw: String?, maxLen: Int): String {
        if (raw.isNullOrEmpty()) return ""
        return raw.filter { !it.isISOControl() }.take(maxLen).trim()
    }

    private fun sanitizeCoverUrl(raw: String?): String? {
        val trimmed = raw?.trim() ?: return null
        if (trimmed.isEmpty() || trimmed.length > 2048 || '\\' in trimmed ||
            trimmed.any { it.isISOControl() } || isSensitiveValue(trimmed)
        ) return null
        return trimmed.takeIf { it.startsWith("https://", true) || it.startsWith("http://", true) }
    }

    private fun sanitizeJsonValue(value: Any?, depth: Int): Any? {
        if (depth > 12 || value == null || value === JSONObject.NULL) return null
        return when (value) {
            is Boolean -> value
            is Number -> value.takeIf { it.toDouble().isFinite() }
            is String -> value.takeIf { it.length <= 4096 && !isSensitiveValue(it) }
            is JSONArray -> JSONArray().apply {
                for (i in 0 until value.length()) {
                    sanitizeJsonValue(value.opt(i), depth + 1)?.let { put(it) }
                }
            }
            is JSONObject -> sanitizeJsonObject(value, depth + 1)
            else -> null
        }
    }

    private fun sanitizeJsonObject(obj: JSONObject, depth: Int): JSONObject {
        val out = JSONObject()
        if (depth > 12) return out
        obj.keys().forEach { k ->
            if (!isSensitiveKey(k)) {
                sanitizeJsonValue(obj.opt(k), depth + 1)?.let { out.put(k, it) }
            }
        }
        return out
    }

    private fun portableSongJson(song: SongModel, privateFile: Boolean): JSONObject {
        if (privateFile) {
            return songToPluginJson(song).apply {
                put("artistText", song.artistText)
                if (song.artists.isNotEmpty()) put("artists", JSONArray().apply {
                    song.artists.forEach { put(JSONObject().put("id", it.id).put("name", it.name)) }
                })
                put("localUri", song.localUri)
            }
        }
        val obj = JSONObject()
        val pluginFields = song.pluginFieldsJson?.let { runCatching { JSONObject(it) }.getOrNull() }
        val idVal: Any = pluginFields?.opt("id")?.takeIf { it is Number } ?: song.id
        obj.put("id", idVal)
        obj.put("sourceId", song.sourceId)
        obj.put("title", cleanText(song.title, 512))
        val artistsArr = JSONArray()
        if (song.artists.isNotEmpty()) {
            song.artists.forEach { artist ->
                val name = cleanText(artist.name, 256)
                if (name.isNotEmpty()) {
                    artistsArr.put(JSONObject().apply {
                        val aid = cleanText(artist.id, 256)
                        if (aid.isNotEmpty()) put("id", aid)
                        put("name", name)
                    })
                }
            }
        }
        if (artistsArr.length() > 0) obj.put("artists", artistsArr)
        val artistText = cleanText(song.artistText, 512)
        if (artistText.isNotEmpty() && artistText != "未知歌手") obj.put("artistText", artistText)
        val albumName = cleanText(song.albumName, 512)
        if (albumName.isNotEmpty()) {
            obj.put("album", JSONObject().apply {
                val alId = cleanText(song.albumId, 256)
                if (alId.isNotEmpty()) put("id", alId)
                put("name", albumName)
            })
            obj.put("albumName", albumName)
        }
        if (song.durationMs > 0L) obj.put("durationMs", song.durationMs)
        sanitizeCoverUrl(song.coverUrl)?.let { obj.put("coverUrl", it) }
        obj.put("kind", if (song.sourceId.equals("local", true)) "local" else "song")
        song.extraJson?.let { raw ->
            runCatching { JSONObject(raw) }.getOrNull()?.let { extra ->
                val cleaned = sanitizeJsonObject(extra, 0)
                if (cleaned.length() > 0) obj.put("data", cleaned)
            }
        }
        return obj
    }

    private fun playlistJson(list: LocalPlaylist, privateFile: Boolean): JSONObject = JSONObject().apply {
        put("id", list.id)
        put("title", list.title)
        if (privateFile) {
            put("name", list.title)
            put("sourceId", "local")
            put("isCloud", false)
        }
        val desc = cleanText(list.description, 2000)
        if (desc.isNotEmpty() || privateFile) put("description", desc)
        val cover = if (privateFile) list.coverUrl else sanitizeCoverUrl(list.coverUrl)
        if (!cover.isNullOrBlank()) put("coverUrl", cover)
        put("createdAt", list.createdAt)
        put("updatedAt", list.updatedAt)
        put("songs", JSONArray().apply { list.songs.distinctBy { it.songKey }.forEach { put(portableSongJson(it, privateFile)) } })
    }

    fun exportSong(song: SongModel): String = portableSongJson(song, false).toString()

    fun encodeSingle(playlist: LocalPlaylist, exportedAt: Long = System.currentTimeMillis()): String =
        JSONObject()
            .put("schema", SCHEMA)
            .put("schemaVersion", SCHEMA_VERSION)
            .put("kind", "playlist")
            .put("exportedAt", exportedAt)
            .put("playlists", JSONArray().put(playlistJson(playlist, false)))
            .toString(2)

    fun encodeAll(lists: List<LocalPlaylist>, exportedAt: Long = System.currentTimeMillis()): String =
        JSONObject()
            .put("schema", SCHEMA)
            .put("schemaVersion", SCHEMA_VERSION)
            .put("kind", "playlists")
            .put("exportedAt", exportedAt)
            .put("playlists", JSONArray().apply { lists.forEach { put(playlistJson(it, false)) } })
            .toString(2)

    fun encode(lists: List<LocalPlaylist>, privateFile: Boolean = false): String =
        if (privateFile) {
            JSONArray().apply { lists.forEach { put(playlistJson(it, true)) } }.toString()
        } else {
            encodeAll(lists)
        }

    private fun JSONObject.normalized(): JSONObject {
        val result = JSONObject()
        keys().forEach { key ->
            val camel = key.replaceFirstChar { it.lowercase() }
            if (!result.has(camel)) result.put(camel, get(key))
        }
        return result
    }

    private fun JSONObject.identity(key: String, maxLen: Int = 512): String {
        val value = get(key)
        require(value is String || value is Long || value is Int)
        return value.toString().trim().also {
            require(it.isNotBlank() && !it.equals("null", true) && it.length <= maxLen && it.none { c -> c.isISOControl() })
        }
    }

    private fun songs(rows: JSONArray, privateFile: Boolean): List<SongModel> = (0 until rows.length()).map { i ->
        val data = rows.getJSONObject(i).normalized()
        val source = data.identity("sourceId", 128)
        data.identity("id", 512)
        require(data.opt("title") is String && cleanText(data.optCleanString("title"), 512).isNotEmpty())
        data.remove("kind")
        if (!privateFile) {
            val keys = buildList { data.keys().forEach { add(it) } }
            keys.forEach { k -> if (isSensitiveKey(k)) data.remove(k) }
        }
        val song = parsePluginSong(data, source)
        val cleanExtra = if (privateFile) {
            song.extraJson
        } else {
            song.extraJson?.let { raw ->
                runCatching { JSONObject(raw) }.getOrNull()?.let { extra ->
                    val sanitized = sanitizeJsonObject(extra, 0)
                    if (sanitized.length() > 0) sanitized.toString() else null
                }
            }
        }
        // 外部 JSON 不授予读取设备文件的权限，仅私有持久化副本恢复系统选择器返回的 URI。
        song.copy(
            localUri = if (privateFile) data.optCleanStringOrNull("localUri") else null,
            coverUrl = if (privateFile) song.coverUrl else sanitizeCoverUrl(song.coverUrl),
            previewUrl = if (privateFile) song.previewUrl else null,
            coverReferer = if (privateFile) song.coverReferer else null,
            extraJson = cleanExtra,
        )
    }.distinctBy { it.songKey }

    fun read(input: InputStream): List<LocalPlaylist> {
        val bytes = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(8192)
        while (true) {
            val n = input.read(buffer)
            if (n < 0) break
            require(bytes.size() + n <= MAX_BYTES) { "文件超过 16 MB" }
            bytes.write(buffer, 0, n)
        }
        return decode(bytes.toByteArray().decodeToString(throwOnInvalidSequence = true))
    }

    fun decode(raw: String, privateFile: Boolean = false): List<LocalPlaylist> {
        // 限制外部文件的字节长度与嵌套深度，避免在递归 JSON 解析阶段耗尽调用栈。
        if (!privateFile) {
            require(raw.toByteArray(Charsets.UTF_8).size <= MAX_BYTES) { "文件超过 16 MB" }
            var depth = 0
            var quoted = false
            var escaped = false
            for (char in raw) {
                when {
                    escaped -> escaped = false
                    quoted && char == '\\' -> escaped = true
                    char == '"' -> quoted = !quoted
                    !quoted && (char == '{' || char == '[') -> require(++depth <= MAX_DEPTH)
                    !quoted && (char == '}' || char == ']') -> require(--depth >= 0)
                }
            }
            require(depth == 0 && !quoted)
        }
        val tokenizer = JSONTokener(raw.removePrefix("\uFEFF"))
        val root = tokenizer.nextValue()
        require(tokenizer.nextClean().code == 0)
        val obj = (root as? JSONObject)?.normalized()
        val lists = when {
            root is JSONArray -> root
            obj == null -> error("需要歌单或歌曲")
            obj.has("schema") -> {
                require(obj.opt("schema") == SCHEMA) { "不支持的歌单协议 schema" }
                require(obj.opt("schemaVersion") == SCHEMA_VERSION) { "不支持的歌单协议版本" }
                val kind = obj.opt("kind")
                if (kind != null && kind !== JSONObject.NULL) {
                    require(kind == "playlist" || kind == "playlists") { "不支持的歌单导出类型" }
                }
                when {
                    obj.opt("playlists") is JSONArray -> {
                        val arr = obj.getJSONArray("playlists")
                        if (kind == "playlist") require(arr.length() == 1) { "单歌单导出文件必须仅包含 1 个歌单" }
                        arr
                    }
                    kind == "playlist" && obj.opt("playlist") is JSONObject -> JSONArray().put(obj.getJSONObject("playlist"))
                    else -> error("统一歌单 JSON 缺少有效的 playlists 数组")
                }
            }
            obj.has("localPlaylists") -> obj.getJSONArray("localPlaylists")
            obj.has("playlists") -> obj.getJSONArray("playlists")
            obj.has("songs") && !obj.has("title") && !obj.has("name") -> obj.getJSONArray("songs")
            else -> JSONArray().put(obj)
        }
        if (lists.length() == 0) return emptyList()
        val first = lists.getJSONObject(0).normalized()
        if (!first.has("songs") && !first.has("tracks")) return listOf(LocalPlaylist("导入的歌曲", songs(lists, privateFile)))
        val result = (0 until lists.length()).mapNotNull { i ->
            val list = lists.getJSONObject(i).normalized()
            if (list.optBoolean("isCloud")) return@mapNotNull null
            val title = (list.opt("title") as? String ?: list.opt("name") as? String)?.trim()
            require(!title.isNullOrBlank() && title.length <= 100 && title.none { it.isISOControl() })
            val rows = list.optJSONArray("songs") ?: list.getJSONArray("tracks")
            val created = list.optLong("createdAt", System.currentTimeMillis())
            LocalPlaylist(
                title = title,
                songs = songs(rows, privateFile),
                id = if (list.has("id") && !list.isNull("id")) list.identity("id", 256) else UUID.randomUUID().toString(),
                createdAt = created,
                updatedAt = list.optLong("updatedAt", created),
                description = cleanText(list.optCleanString("description"), 2000),
                coverUrl = if (privateFile) list.optCleanStringOrNull("coverUrl") else sanitizeCoverUrl(list.optCleanStringOrNull("coverUrl")),
            )
        }
        return mergePlaylists(emptyList(), result)
    }
}
