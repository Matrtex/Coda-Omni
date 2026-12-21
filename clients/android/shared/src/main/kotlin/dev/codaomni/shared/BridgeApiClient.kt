// Android 与 Wear OS 共享的轻量 Bridge 服务客户端（完整覆推荐、搜索、音源/歌词/评论、插件管理、洛雪脚本与跨端同步）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

class BridgeApiClient(initialBaseUrl: String = "http://10.0.2.2:4318") {
    private var normalizedBase = initialBaseUrl.trim().trimEnd('/')

    var baseUrl: String
        get() = normalizedBase
        set(value) {
            val clean = value.trim().trimEnd('/')
            normalizedBase = clean.ifEmpty { "http://10.0.2.2:4318" }
        }

    suspend fun checkHealth(): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val res = request("GET", "/api/health")
            res.optBoolean("ok", false)
        }.getOrDefault(false)
    }

    suspend fun listPlugins(): List<PluginSummaryModel> = withContext(Dispatchers.IO) {
        runCatching {
            val root = request("GET", "/api/plugins")
            val arr = root.optJSONArray("plugins") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    val item = arr.getJSONObject(i)
                    val manifest = item.getJSONObject("manifest")
                    val nameRaw = manifest.opt("name")
                    val name = when (nameRaw) {
                        is JSONObject -> nameRaw.optString("zh-Hans", item.optString("id"))
                        else -> nameRaw?.toString() ?: item.optString("id")
                    }
                    add(
                        PluginSummaryModel(
                            id = item.optString("id"),
                            name = name,
                            version = manifest.optString("version", "1.0.0"),
                            mode = item.optString("mode", "enabled"),
                            active = item.optBoolean("active", false),
                        ),
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    suspend fun setPluginMode(pluginId: String, mode: String): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().put("mode", mode)
            request("PATCH", "/api/plugins/$pluginId/mode", body.toString())
            true
        }.getOrDefault(false)
    }

    suspend fun installPluginFromUrl(pluginUrl: String): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().put("url", pluginUrl)
            request("POST", "/api/plugins/install-url", body.toString())
            true
        }.getOrDefault(false)
    }

    suspend fun installLxScript(code: String, filename: String = "custom-lx.js"): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().put("code", code).put("filename", filename)
            request("POST", "/api/lx-sources", body.toString())
            true
        }.getOrDefault(false)
    }

    suspend fun fetchRecommend(): List<SongModel> = withContext(Dispatchers.IO) {
        runCatching {
            val root = request("GET", "/api/recommend")
            val arr = root.optJSONArray("tracks") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    add(parseSongObject(arr.getJSONObject(i), "plugin"))
                }
            }
        }.getOrDefault(emptyList())
    }

    suspend fun aggregateSearchSongs(keyword: String): List<SongModel> = withContext(Dispatchers.IO) {
        val body = JSONObject()
            .put("keyword", keyword)
            .put("type", "songs")
            .put("limit", 25)
            .put("offset", 0)
        val root = request("POST", "/api/aggregate/search", body.toString())
        val buckets = root.optJSONArray("results") ?: return@withContext emptyList()
        buildList {
            for (b in 0 until buckets.length()) {
                val bucket = buckets.getJSONObject(b)
                val sourceId = bucket.optString("sourceId", "plugin")
                val items = bucket.optJSONArray("items") ?: continue
                for (i in 0 until items.length()) {
                    add(parseSongObject(items.getJSONObject(i), sourceId))
                }
            }
        }
    }

    suspend fun resolveAudio(song: SongModel, quality: String = "lossless"): Pair<String, String>? =
        withContext(Dispatchers.IO) {
            runCatching {
                val body = JSONObject()
                    .put("song", songToJson(song))
                    .put("quality", quality)
                val root = request("POST", "/api/playback/resolve", body.toString())
                val audio = root.optJSONObject("audio") ?: return@runCatching null
                val proxied = audio.optString("proxiedUrl")
                val url = if (proxied.isNotBlank()) {
                    if (proxied.startsWith("http")) proxied else "$normalizedBase$proxied"
                } else {
                    audio.optString("url")
                }
                if (url.isBlank()) return@runCatching null
                val q = audio.optString("quality", quality)
                val br = if (audio.has("bitrate")) audio.optDouble("bitrate", 0.0) else null
                url to MusicFormatters.formatQualityLabel(q, br)
            }.getOrNull()
        }

    suspend fun resolveLyrics(song: SongModel): Triple<String?, String?, String?> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject()
                .put("song", songToJson(song))
                .put("allowCommunityFallback", true)
            val root = request("POST", "/api/lyrics/resolve", body.toString())
            val lyr = root.optJSONObject("lyrics") ?: return@runCatching Triple(null, null, null)
            val mainObj = lyr.optJSONObject("main")
            val lrc = mainObj?.optString("text")?.ifBlank { null } ?: lyr.optString("lrc").ifBlank { null }
            val trans = lyr.optString("translation").ifBlank { null }
            val roman = lyr.optString("romanization").ifBlank { null }
            Triple(lrc, trans, roman)
        }.getOrDefault(Triple(null, null, null))
    }

    suspend fun fetchComments(song: SongModel): List<CommentItemModel> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject().put("song", songToJson(song)).put("limit", 20).put("offset", 0)
            val root = request("POST", "/api/comments", body.toString())
            val arr = root.optJSONArray("items") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    val row = arr.getJSONObject(i)
                    val user = row.optJSONObject("user")
                    add(
                        CommentItemModel(
                            id = row.optString("id"),
                            nickname = user?.optString("nickname", "听友") ?: "听友",
                            content = row.optString("content"),
                            likedCount = row.optInt("likedCount", 0),
                        ),
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    suspend fun pushSyncSnapshot(likedSongs: List<SongModel>): Boolean = withContext(Dispatchers.IO) {
        runCatching {
            val likedArr = JSONArray()
            likedSongs.forEach { likedArr.put(songToJson(it)) }
            val prefs = JSONObject()
                .put("preferredQuality", "lossless")
                .put("alwaysHighestQuality", false)
                .put("preferSpatialAudio", false)
                .put("autoMixEnabled", true)
                .put("crossfadeSeconds", 4)
                .put("lyricsShowTranslation", true)
                .put("lyricsShowRomanization", true)
                .put("lyricsFilterMetadata", true)
                .put("lyricsFontScale", 1)
                .put("themeMode", "dark")
                .put("volume", 0.85)
            val snapshot = JSONObject()
                .put("version", 1)
                .put("updatedAt", System.currentTimeMillis())
                .put("deviceId", "android-native")
                .put("likedSongs", likedArr)
                .put("playlists", JSONArray())
                .put("history", JSONArray())
                .put("preferences", prefs)
                .put("pluginSources", JSONArray())
            request("PUT", "/api/sync", JSONObject().put("snapshot", snapshot).toString())
            true
        }.getOrDefault(false)
    }

    suspend fun pullSyncLikedSongs(): List<SongModel> = withContext(Dispatchers.IO) {
        runCatching {
            val root = request("GET", "/api/sync")
            val snapshot = root.optJSONObject("snapshot") ?: return@runCatching emptyList()
            val arr = snapshot.optJSONArray("likedSongs") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    add(parseSongObject(arr.getJSONObject(i), "sync"))
                }
            }
        }.getOrDefault(emptyList())
    }

    internal fun parseSongObject(s: JSONObject, fallbackSource: String): SongModel {
        val albumObj = s.optJSONObject("album")
        val albumName = albumObj?.optString("name")?.ifBlank { null }
            ?: s.optString("albumName").ifBlank { null }
            ?: (s.opt("album") as? String)?.ifBlank { null }
            ?: ""
        return SongModel(
            id = s.optString("id"),
            sourceId = s.optString("sourceId", fallbackSource),
            title = s.optString("title"),
            artistText = extractArtistText(s),
            albumName = albumName,
            durationMs = s.optLong("durationMs", 0L),
            coverUrl = s.optString("coverUrl").ifBlank { null },
        )
    }

    private fun songToJson(song: SongModel): JSONObject = JSONObject()
        .put("id", song.id)
        .put("sourceId", song.sourceId)
        .put("title", song.title)
        .put("artists", song.artistText)
        .put("durationMs", song.durationMs)

    private fun extractArtistText(song: JSONObject): String {
        val raw = song.opt("artists")
        if (raw is String && raw.isNotBlank()) return raw
        val arr = song.optJSONArray("artists") ?: return "未知歌手"
        val names = buildList {
            for (i in 0 until arr.length()) {
                val name = arr.optJSONObject(i)?.optString("name")
                if (!name.isNullOrBlank()) add(name)
            }
        }
        return if (names.isEmpty()) "未知歌手" else names.joinToString(" / ")
    }

    internal fun request(method: String, path: String, jsonBody: String? = null): JSONObject {
        val conn = (URL("$normalizedBase$path").openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 12_000
            readTimeout = 15_000
            if (jsonBody != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
        }
        try {
            if (jsonBody != null) {
                conn.outputStream.use { it.write(jsonBody.toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: "{}"
            if (code !in 200..299) {
                throw IllegalStateException("HTTP $code: $text")
            }
            return JSONObject(text)
        } finally {
            conn.disconnect()
        }
    }
}
