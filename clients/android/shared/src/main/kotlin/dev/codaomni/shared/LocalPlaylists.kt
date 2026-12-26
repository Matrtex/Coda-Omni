// 导入旧版 WPF、Web 歌单及单曲引用，校验整份文件后按歌单和曲目身份合并。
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
        var index = result.indexOfFirst { it.id == list.id }
        if (index < 0) index = result.indexOfFirst { it.title.equals(list.title, true) }
        if (index < 0) {
            result.add(list.copy(songs = list.songs.distinctBy { it.songKey }))
        } else {
            val old = result[index]
            val merged = (old.songs + list.songs).distinctBy { it.songKey }
            if (merged.size > old.songs.size) result[index] = old.update(merged)
        }
    }
    return result
}

object PlaylistJson {
    private const val MAX_BYTES = 16 * 1024 * 1024

    private fun songJson(song: SongModel, privateFile: Boolean): JSONObject = songToPluginJson(song).apply {
        put("artistText", song.artistText)
        if (song.artists.isNotEmpty()) put("artists", JSONArray().apply {
            song.artists.forEach { put(JSONObject().put("id", it.id).put("name", it.name)) }
        })
        if (privateFile) put("localUri", song.localUri)
    }

    fun exportSong(song: SongModel) = songJson(song, false).toString()

    fun encode(lists: List<LocalPlaylist>, privateFile: Boolean = false): String = JSONArray().apply {
        lists.forEach { list ->
            put(JSONObject().put("id", list.id).put("title", list.title).put("name", list.title)
                .put("sourceId", "local").put("isCloud", false)
                .put("description", list.description).put("coverUrl", list.coverUrl)
                .put("createdAt", list.createdAt).put("updatedAt", list.updatedAt)
                .put("songs", JSONArray().apply { list.songs.forEach { put(songJson(it, privateFile)) } }))
        }
    }.toString()

    private fun JSONObject.normalized(): JSONObject {
        val result = JSONObject()
        keys().forEach { key -> result.put(key.replaceFirstChar { it.lowercase() }, get(key)) }
        return result
    }

    private fun JSONObject.identity(key: String): String {
        val value = get(key)
        require(value is String || value is Long || value is Int)
        return value.toString().trim().also { require(it.isNotBlank() && it != "null") }
    }

    private fun songs(rows: JSONArray, privateFile: Boolean): List<SongModel> = (0 until rows.length()).map { i ->
        val data = rows.getJSONObject(i).normalized()
        val source = data.identity("sourceId")
        data.identity("id")
        require(data.opt("title") is String && data.optCleanString("title").isNotEmpty())
        val song = parsePluginSong(data, source)
        // 外部 JSON 不授予读取设备文件的权限。仅私有持久化副本恢复系统选择器返回的 URI。
        song.copy(localUri = if (privateFile) data.optCleanStringOrNull("localUri") else null,
            coverUrl = song.coverUrl?.takeIf { it.startsWith("https://") || it.startsWith("http://") })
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
        // 限制外部文件的嵌套深度，避免在递归 JSON 解析阶段耗尽调用栈。
        if (!privateFile) {
            var depth = 0
            var quoted = false
            var escaped = false
            for (char in raw) {
                when {
                    escaped -> escaped = false
                    quoted && char == '\\' -> escaped = true
                    char == '"' -> quoted = !quoted
                    !quoted && (char == '{' || char == '[') -> require(++depth <= 64)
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
            require(!title.isNullOrBlank())
            val rows = list.optJSONArray("songs") ?: list.getJSONArray("tracks")
            val created = list.optLong("createdAt", System.currentTimeMillis())
            LocalPlaylist(title, songs(rows, privateFile),
                if (list.has("id")) list.identity("id") else UUID.randomUUID().toString(),
                created, list.optLong("updatedAt", created), list.optCleanString("description"),
                list.optCleanStringOrNull("coverUrl"))
        }
        return mergePlaylists(emptyList(), result)
    }
}
