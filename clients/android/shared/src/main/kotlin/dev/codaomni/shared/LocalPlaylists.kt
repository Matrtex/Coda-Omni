// 全端统一版本化歌单 JSON（v1）编解码、旧版 WPF/Web/Android 兼容、冲突合并与敏感信息/坏文件保护。
package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.io.InputStream
import java.util.Locale
import java.util.UUID

data class LocalPlaylist(
    val title: String,
    val songs: List<SongModel> = emptyList(),
    val id: String = UUID.randomUUID().toString(),
    val createdAt: Long = System.currentTimeMillis(),
    val updatedAt: Long = createdAt,
    val description: String = "",
    val coverUrl: String? = null,
    val coverImage: PlaylistCoverImage? = null,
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
            val nextCoverImg = old.coverImage ?: list.coverImage
            if (merged.size > old.songs.size || nextDesc != old.description || nextCover != old.coverUrl || nextCoverImg != old.coverImage) {
                result[index] = old.copy(
                    songs = merged,
                    description = nextDesc,
                    coverUrl = nextCover,
                    coverImage = nextCoverImg,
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
    const val MAX_BYTES = 16 * 1024 * 1024
    private const val MAX_DEPTH = 64

    private fun portableSongJson(song: SongModel, privateFile: Boolean): JSONObject {
        if (privateFile) {
            return songToPluginJson(song).apply {
                put("kind", song.normalizedKind)
                put("artistText", song.artistText)
                if (song.artists.isNotEmpty()) put("artists", JSONArray().apply {
                    song.artists.forEach { put(JSONObject().put("id", it.id).put("name", it.name)) }
                })
                put("localUri", song.localUri)
            }
        }
        val obj = JSONObject()
        val id = PlaylistSanitize.cleanText(song.id, 512)
        val sourceId = PlaylistSanitize.cleanText(song.sourceId, 128).ifEmpty { "local" }
        val title = PlaylistSanitize.cleanText(song.title, 512)
        require(id.isNotEmpty() && title.isNotEmpty()) { "导出曲目缺少 id 或 title" }
        obj.put("id", id)
        obj.put("sourceId", sourceId)
        obj.put("title", title)
        val artistsArr = JSONArray()
        if (song.artists.isNotEmpty()) {
            song.artists.forEach { artist ->
                val name = PlaylistSanitize.cleanText(artist.name, 256)
                if (name.isNotEmpty()) {
                    artistsArr.put(JSONObject().apply {
                        val aid = PlaylistSanitize.cleanText(artist.id, 256)
                        if (aid.isNotEmpty()) put("id", aid)
                        put("name", name)
                    })
                }
            }
        }
        if (artistsArr.length() > 0) obj.put("artists", artistsArr)
        val artistText = PlaylistSanitize.cleanText(song.artistText, 512)
        if (artistText.isNotEmpty() && artistText != "未知歌手") obj.put("artistText", artistText)
        val albumName = PlaylistSanitize.cleanText(song.albumName, 512)
        if (albumName.isNotEmpty()) {
            obj.put("album", JSONObject().apply {
                val alId = PlaylistSanitize.cleanText(song.albumId, 256)
                if (alId.isNotEmpty()) put("id", alId)
                put("name", albumName)
            })
            obj.put("albumName", albumName)
        }
        if (song.durationMs > 0L) obj.put("durationMs", song.durationMs)
        PlaylistSanitize.sanitizeCoverUrl(song.coverUrl)?.let { obj.put("coverUrl", it) }
        obj.put("kind", song.normalizedKind)
        song.extraJson?.let { raw ->
            runCatching { JSONObject(raw) }.getOrNull()?.let { extra ->
                val cleaned = PlaylistSanitize.sanitizeJsonObject(extra, 0)
                if (cleaned.length() > 0) obj.put("data", cleaned)
            }
        }
        return obj
    }

    private fun playlistJson(list: LocalPlaylist, privateFile: Boolean, totalCoverBytes: IntArray): JSONObject = JSONObject().apply {
        put("id", list.id)
        put("title", list.title)
        if (privateFile) {
            put("name", list.title)
            put("sourceId", "local")
            put("isCloud", false)
        }
        val desc = PlaylistSanitize.cleanText(list.description, 2000)
        if (desc.isNotEmpty() || privateFile) put("description", desc)
        val cover = if (privateFile) list.coverUrl else PlaylistSanitize.sanitizeCoverUrl(list.coverUrl)
        if (!cover.isNullOrBlank()) put("coverUrl", cover)
        list.coverImage?.let { cov ->
            val (validated, byteLen) = PlaylistCoverValidator.validate(cov)
            if (!privateFile) {
                totalCoverBytes[0] += byteLen
                require(totalCoverBytes[0] <= PlaylistCoverValidator.TOTAL_MAX_BYTES) {
                    "歌单内嵌封面总大小超出 4 MiB 限制"
                }
            }
            put("coverImage", PlaylistCoverValidator.toJson(validated))
        }
        put("createdAt", list.createdAt)
        put("updatedAt", list.updatedAt)
        put("songs", JSONArray().apply { list.songs.distinctBy { it.songKey }.forEach { put(portableSongJson(it, privateFile)) } })
    }

    fun exportSong(song: SongModel): String = portableSongJson(song, false).toString()

    fun encodeSingle(playlist: LocalPlaylist, exportedAt: Long = System.currentTimeMillis()): String {
        val budget = intArrayOf(0)
        return JSONObject()
            .put("schema", SCHEMA)
            .put("schemaVersion", SCHEMA_VERSION)
            .put("kind", "playlist")
            .put("exportedAt", exportedAt)
            .put("playlists", JSONArray().put(playlistJson(playlist, false, budget)))
            .toString(2)
    }

    fun encodeAll(lists: List<LocalPlaylist>, exportedAt: Long = System.currentTimeMillis()): String {
        val budget = intArrayOf(0)
        return JSONObject()
            .put("schema", SCHEMA)
            .put("schemaVersion", SCHEMA_VERSION)
            .put("kind", "playlists")
            .put("exportedAt", exportedAt)
            .put("playlists", JSONArray().apply { lists.forEach { put(playlistJson(it, false, budget)) } })
            .toString(2)
    }

    fun encode(lists: List<LocalPlaylist>, privateFile: Boolean = false): String =
        if (privateFile) {
            val budget = intArrayOf(0)
            JSONArray().apply { lists.forEach { put(playlistJson(it, true, budget)) } }.toString()
        } else {
            encodeAll(lists)
        }

    private fun JSONObject.normalized(): JSONObject {
        val result = JSONObject()
        keys().forEach { key ->
            val camel = key.replaceFirstChar { it.lowercase(Locale.US) }
            if (!result.has(camel)) result.put(camel, get(key))
        }
        return result
    }

    private fun isStrictInt(value: Any?): Boolean = value is Int || value is Long

    private fun JSONObject.identity(key: String, maxLen: Int = 512): String {
        val value = get(key)
        require(value is String || value is Long || value is Int) { "非法标识字段类型: $key" }
        return value.toString().trim().also {
            require(it.isNotBlank() && !it.equals("null", true) && it.length <= maxLen && it.none { c -> c.isISOControl() }) {
                "非法标识字段值: $key"
            }
        }
    }

    private fun parsePortableSong(data: JSONObject, source: String): SongModel {
        val rawId = data.get("id")
        val id = data.identity("id", 512)
        val rawTitle = data.opt("title") as? String ?: error("曲目缺少标题")
        val title = PlaylistSanitize.cleanText(rawTitle, 512)
        require(title.isNotEmpty()) { "曲目标题不能为空" }

        val artists = mutableListOf<ArtistItemModel>()
        val artistsRaw = data.opt("artists")
        if (artistsRaw is JSONArray) {
            for (i in 0 until artistsRaw.length()) {
                when (val item = artistsRaw.opt(i)) {
                    is String -> PlaylistSanitize.cleanText(item, 256).takeIf { it.isNotEmpty() }?.let {
                        artists.add(ArtistItemModel(id = "", sourceId = source, name = it))
                    }
                    is JSONObject -> {
                        val ao = item.normalized()
                        val name = PlaylistSanitize.cleanText(ao.opt("name") as? String, 256)
                        if (name.isNotEmpty()) {
                            val aid = PlaylistSanitize.cleanText(ao.opt("id")?.takeIf { it is String || it is Int || it is Long }?.toString(), 256)
                            artists.add(ArtistItemModel(id = aid, sourceId = source, name = name))
                        }
                    }
                }
            }
        } else if (artistsRaw is String) {
            PlaylistSanitize.cleanText(artistsRaw, 256).takeIf { it.isNotEmpty() }?.let {
                artists.add(ArtistItemModel(id = "", sourceId = source, name = it))
            }
        }

        val artistTextRaw = PlaylistSanitize.cleanText(
            (data.opt("artistText") as? String) ?: (data.opt("artist") as? String),
            512,
        )
        val artistText = artistTextRaw.ifEmpty {
            artists.joinToString(" / ") { it.name }.ifEmpty { "未知歌手" }
        }
        val artistId = PlaylistSanitize.cleanText(
            data.opt("artistId")?.takeIf { it is String || it is Int || it is Long }?.toString(),
            256,
        ).ifEmpty { artists.firstOrNull()?.id.orEmpty() }

        val albumObj = (data.opt("album") as? JSONObject)?.normalized()
        val albumName = PlaylistSanitize.cleanText(
            (data.opt("albumName") as? String)
                ?: (albumObj?.opt("name") as? String)
                ?: (data.opt("album") as? String),
            512,
        )
        val albumId = PlaylistSanitize.cleanText(
            (data.opt("albumId") ?: albumObj?.opt("id"))?.takeIf { it is String || it is Int || it is Long }?.toString(),
            256,
        )
        val durationMs = when (val d = data.opt("durationMs")) {
            is Number -> d.toDouble().takeIf { it.isFinite() && it > 0.0 }?.toLong() ?: 0L
            else -> 0L
        }
        val coverUrl = PlaylistSanitize.sanitizeCoverUrl(data.opt("coverUrl") as? String)
        val kind = if (data.has("kind") && !data.isNull("kind")) {
            val rawKindObj = data.opt("kind")
            require(rawKindObj is String) { "曲目 kind 必须为字符串" }
            when (val k = rawKindObj.trim().lowercase(Locale.US)) {
                "cloud", "local", "song" -> k
                else -> throw IllegalArgumentException("不支持的曲目类型 kind: $rawKindObj")
            }
        } else {
            if (source.equals("local", true)) "local" else "song"
        }
        val rawExtra = (data.opt("data") as? JSONObject) ?: (data.opt("extra") as? JSONObject)
        val cleanExtra = rawExtra?.let { PlaylistSanitize.sanitizeJsonObject(it, 0) }
            ?.takeIf { it.length() > 0 }?.toString()
        val safePluginFields = if (rawId is Int || rawId is Long) JSONObject().put("id", rawId).toString() else null

        return SongModel(
            id = id,
            sourceId = source,
            title = title,
            artistText = artistText,
            albumName = albumName,
            durationMs = durationMs,
            coverUrl = coverUrl,
            localUri = null,
            artistId = artistId,
            albumId = albumId,
            previewUrl = null,
            cid = 0L,
            extraJson = cleanExtra,
            coverReferer = null,
            pluginFieldsJson = safePluginFields,
            artists = artists,
            kind = kind,
        )
    }

    private fun songs(rows: JSONArray, privateFile: Boolean): List<SongModel> = (0 until rows.length()).map { i ->
        val data = rows.getJSONObject(i).normalized()
        val source = data.identity("sourceId", 128)
        data.identity("id", 512)
        if (!privateFile) {
            parsePortableSong(data, source)
        } else {
            require(data.opt("title") is String && PlaylistSanitize.cleanText(data.optCleanString("title"), 512).isNotEmpty())
            val song = parsePluginSong(data, source)
            song.copy(localUri = data.optCleanStringOrNull("localUri"))
        }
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
        val prepared = PlaylistSanitize.quoteLargeIntegerIdFields(raw.removePrefix("\uFEFF"))
        val tokenizer = JSONTokener(prepared)
        val root = tokenizer.nextValue()
        require(tokenizer.nextClean().code == 0)
        val obj = (root as? JSONObject)?.normalized()
        val lists = when {
            root is JSONArray -> root
            obj == null -> error("需要歌单或歌曲")
            obj.has("schema") || obj.has("schemaVersion") || obj.has("formatVersion") || obj.has("protocolVersion") -> {
                require(!obj.has("formatVersion") && !obj.has("protocolVersion")) { "不支持的歌单协议版本标记" }
                require(obj.opt("schema") == SCHEMA) { "不支持的歌单协议 schema" }
                val ver = obj.opt("schemaVersion")
                require(isStrictInt(ver) && (ver as Number).toLong() == SCHEMA_VERSION.toLong()) { "不支持的歌单协议版本" }
                val kind = obj.opt("kind")
                require(kind == "playlist" || kind == "playlists") { "统一歌单 JSON 缺少或包含非法根 kind" }
                require(obj.has("exportedAt")) { "统一歌单 JSON 缺少 exportedAt" }
                val exp = obj.opt("exportedAt")
                require(isStrictInt(exp) && (exp as Number).toLong() >= 0L) { "统一歌单 JSON 包含非法 exportedAt" }
                val arr = obj.opt("playlists") as? JSONArray ?: error("统一歌单 JSON 缺少有效的 playlists 数组")
                if (kind == "playlist") require(arr.length() == 1) { "单歌单导出文件必须仅包含 1 个歌单" }
                arr
            }
            obj.has("version") -> {
                val snapVer = obj.opt("version")
                val arr = obj.opt("playlists") as? JSONArray
                require(isStrictInt(snapVer) && (snapVer as Number).toLong() == 1L && arr != null) { "不支持的快照版本" }
                arr
            }
            obj.has("localPlaylists") -> obj.getJSONArray("localPlaylists")
            obj.has("playlists") -> obj.getJSONArray("playlists")
            obj.has("songs") && !obj.has("title") && !obj.has("name") -> obj.getJSONArray("songs")
            else -> JSONArray().put(obj)
        }
        if (lists.length() == 0) return emptyList()
        val first = lists.getJSONObject(0).normalized()
        if (!first.has("songs") && !first.has("tracks")) return listOf(LocalPlaylist("导入的歌曲", songs(lists, privateFile)))
        var totalCoverBytes = 0
        val result = (0 until lists.length()).mapNotNull { i ->
            val list = lists.getJSONObject(i).normalized()
            if (list.optBoolean("isCloud")) return@mapNotNull null
            val title = (list.opt("title") as? String ?: list.opt("name") as? String)?.trim()
            require(!title.isNullOrBlank() && title.length <= 100 && title.none { it.isISOControl() })
            val rows = list.optJSONArray("songs") ?: list.getJSONArray("tracks")
            val created = list.optLong("createdAt", System.currentTimeMillis())
            val coverImg = if (list.has("coverImage") && !list.isNull("coverImage")) {
                val (validated, byteLen) = PlaylistCoverValidator.validateJson(list.get("coverImage"))
                if (!privateFile) {
                    totalCoverBytes += byteLen
                    require(totalCoverBytes <= PlaylistCoverValidator.TOTAL_MAX_BYTES) {
                        "歌单内嵌封面总大小超出 4 MiB 限制"
                    }
                }
                validated
            } else null
            LocalPlaylist(
                title = title,
                songs = songs(rows, privateFile),
                id = if (list.has("id") && !list.isNull("id")) list.identity("id", 256) else UUID.randomUUID().toString(),
                createdAt = created,
                updatedAt = list.optLong("updatedAt", created),
                description = PlaylistSanitize.cleanText(list.optCleanString("description"), 2000),
                coverUrl = if (privateFile) list.optCleanStringOrNull("coverUrl") else PlaylistSanitize.sanitizeCoverUrl(list.optCleanStringOrNull("coverUrl")),
                coverImage = coverImg,
            )
        }
        return mergePlaylists(emptyList(), result)
    }
}
