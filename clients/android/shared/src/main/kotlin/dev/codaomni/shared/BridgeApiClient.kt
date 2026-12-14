// Android 与 Wear OS 共享的轻量 Bridge 服务客户端（零第三方网络依赖，协程异步调度）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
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

    suspend fun fetchRecommend(): List<SongModel> = withContext(Dispatchers.IO) {
        runCatching {
            val root = request("GET", "/api/recommend")
            val arr = root.optJSONArray("tracks") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    val s = arr.getJSONObject(i)
                    add(
                        SongModel(
                            id = s.optString("id"),
                            sourceId = s.optString("sourceId", "plugin"),
                            title = s.optString("title"),
                            artistText = extractArtistText(s),
                            durationMs = s.optLong("durationMs", 0L),
                            coverUrl = s.optString("coverUrl").ifBlank { null },
                        )
                    )
                }
            }
        }.getOrDefault(emptyList())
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
                        )
                    )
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
                    val s = items.getJSONObject(i)
                    add(
                        SongModel(
                            id = s.optString("id"),
                            sourceId = sourceId,
                            title = s.optString("title"),
                            artistText = extractArtistText(s),
                            durationMs = s.optLong("durationMs", 0L),
                            coverUrl = s.optString("coverUrl").ifBlank { null },
                        )
                    )
                }
            }
        }
    }

    suspend fun resolveAudio(song: SongModel, quality: String = "lossless"): Pair<String, String>? =
        withContext(Dispatchers.IO) {
            runCatching {
                val body = JSONObject()
                    .put(
                        "song",
                        JSONObject()
                            .put("id", song.id)
                            .put("sourceId", song.sourceId)
                            .put("title", song.title)
                            .put("artists", song.artistText)
                            .put("durationMs", song.durationMs),
                    )
                    .put("quality", quality)
                val root = request("POST", "/api/playback/resolve", body.toString())
                val audio = root.optJSONObject("audio") ?: return@runCatching null
                val url = audio.optString("url")
                if (url.isBlank()) return@runCatching null
                val q = audio.optString("quality", quality)
                val br = if (audio.has("bitrate")) audio.optDouble("bitrate", 0.0) else null
                url to MusicFormatters.formatQualityLabel(q, br)
            }.getOrNull()
        }

    suspend fun resolveLyrics(song: SongModel): Pair<String?, String?> = withContext(Dispatchers.IO) {
        runCatching {
            val body = JSONObject()
                .put(
                    "song",
                    JSONObject()
                        .put("id", song.id)
                        .put("sourceId", song.sourceId)
                        .put("title", song.title)
                        .put("artists", song.artistText)
                        .put("durationMs", song.durationMs),
                )
                .put("allowCommunityFallback", true)
            val root = request("POST", "/api/lyrics/resolve", body.toString())
            val lyr = root.optJSONObject("lyrics") ?: return@runCatching (null to null)
            lyr.optString("lrc").ifBlank { null } to lyr.optString("translation").ifBlank { null }
        }.getOrDefault(null to null)
    }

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

    private fun request(method: String, path: String, jsonBody: String? = null): JSONObject {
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
            val stream = if (conn.responseCode in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: "{}"
            return JSONObject(text)
        } finally {
            conn.disconnect()
        }
    }
}
