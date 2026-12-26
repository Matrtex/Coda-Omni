// Android 与 Wear OS 共享的统一纯插件音乐引擎客户端：离线默认本机 QuickJS 沙盒按需执行已下载插件，在线兼容自托管 Bridge。

package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

class BridgeApiClient(
    initialBaseUrl: String = "",
    storage: DirectStorage = MemoryDirectStorage(),
) {
    @Volatile
    private var normalizedBase = initialBaseUrl.trim().trimEnd('/')
    val pluginEngine = LocalPluginEngine(storage)
    val playbackGeneration = pluginEngine.playbackCache.generation.asStateFlow()
    @Volatile
    private var remoteAccounts = emptyMap<String, PlatformAccountModel>()

    internal fun updateRemoteAccounts(accounts: List<PlatformAccountModel>) {
        val next = accounts.associateBy { it.sourceId }
        if (next != remoteAccounts) {
            remoteAccounts = next
            pluginEngine.playbackCache.invalidate()
        }
    }

    @Volatile
    var remoteBridgeOnline: Boolean = false
        private set

    var baseUrl: String
        get() = normalizedBase
        set(value) {
            normalizedBase = value.trim().trimEnd('/')
            remoteAccounts = emptyMap()
            pluginEngine.playbackCache.invalidate()
            remoteBridgeOnline = false
        }

    val hasConfiguredBridge: Boolean
        get() = normalizedBase.isNotBlank()

    suspend fun checkHealth(): Boolean = withContext(Dispatchers.IO) {
        if (normalizedBase.isBlank()) {
            remoteBridgeOnline = false
            return@withContext false
        }
        val ok = runCatching {
            val res = request("GET", "/api/health", connectTimeoutMs = 1_600, readTimeoutMs = 2_000)
            res.optBoolean("ok", false)
        }.getOrDefault(false)
        if (remoteBridgeOnline != ok) pluginEngine.playbackCache.invalidate()
        remoteBridgeOnline = ok
        ok
    }

    suspend fun listPlugins(): List<PluginSummaryModel> = withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) return@withContext pluginEngine.listPluginSummaries()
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
        if (!remoteBridgeOnline) return@withContext pluginEngine.setPluginMode(pluginId, mode)
        runCatching {
            request("PATCH", "/api/plugins/$pluginId/mode", JSONObject().put("mode", mode).toString())
            true
        }.getOrDefault(false)
    }

    suspend fun installPluginFromUrl(pluginUrl: String, sha256: String? = null): Boolean = withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) {
            return@withContext runCatching { pluginEngine.installPluginFromUrl(pluginUrl, sha256); true }.getOrDefault(false)
        }
        runCatching {
            val body = JSONObject().put("url", pluginUrl).apply { if (!sha256.isNullOrBlank()) put("sha256", sha256) }
            request("POST", "/api/plugins/install-url", body.toString())
            true
        }.getOrDefault(false)
    }

    suspend fun installLxScript(code: String, filename: String = "custom-lx.js"): Boolean = withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) return@withContext false
        runCatching {
            request("POST", "/api/lx-sources", JSONObject().put("code", code).put("filename", filename).toString())
            true
        }.getOrDefault(false)
    }

    suspend fun fetchRecommend(): List<SongModel> = fetchRecommendBundle().tracks

    suspend fun fetchHotSearchKeywords(sourceId: String = "aggregate"): List<String> = withContext(Dispatchers.IO) {
        if (remoteBridgeOnline) {
            return@withContext runCatching {
                val sid = sourceId.trim().ifEmpty { "aggregate" }
                val root = request("GET", "/api/search/hot?sourceId=${URLEncoder.encode(sid, "UTF-8")}")
                val arr = root.optJSONArray("keywords") ?: return@runCatching emptyList()
                buildList {
                    for (i in 0 until arr.length()) {
                        val kw = arr.optString(i).trim()
                        if (kw.isNotEmpty()) add(kw)
                    }
                }
            }.getOrDefault(emptyList())
        }
        pluginEngine.fetchHotSearchKeywords(sourceId)
    }

    suspend fun fetchRecommendBundle(pluginId: String? = null): RecommendBundleModel = withContext(Dispatchers.IO) {
        if (remoteBridgeOnline) {
            return@withContext runCatching {
                val cleanId = pluginId?.trim().orEmpty()
                val path = if (cleanId.isEmpty() || cleanId.equals("aggregate", ignoreCase = true)) {
                    "/api/recommend"
                } else {
                    "/api/recommend?pluginId=${URLEncoder.encode(cleanId, "UTF-8")}"
                }
                val root = request("GET", path)
                val tracks = buildList {
                    val arr = root.optJSONArray("tracks")
                    if (arr != null) {
                        for (i in 0 until arr.length()) add(parseSongObject(arr.getJSONObject(i), cleanId.ifEmpty { "plugin" }))
                    }
                }
                val playlists = buildList {
                    val arr = root.optJSONArray("playlists")
                    if (arr != null) {
                        for (i in 0 until arr.length()) parsePlaylistObject(arr.optJSONObject(i), cleanId.ifEmpty { "plugin" })?.let { add(it) }
                    }
                }
                val albums = buildList {
                    val arr = root.optJSONArray("albums")
                    if (arr != null) {
                        for (i in 0 until arr.length()) parseAlbumObject(arr.optJSONObject(i), cleanId.ifEmpty { "plugin" })?.let { add(it) }
                    }
                }
                RecommendBundleModel(tracks = tracks, playlists = playlists, albums = albums)
            }.getOrDefault(RecommendBundleModel())
        }
        pluginEngine.fetchRecommendBundle(pluginId)
    }

    suspend fun fetchSourcePlaylists(sourceId: String): List<PlaylistItemModel> =
        fetchAccountLibrary(sourceId)?.playlists.orEmpty()

    suspend fun fetchPlaylistDetail(sourceId: String, playlistId: String, name: String = ""): List<SongModel> =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                return@withContext runCatching {
                    val body = JSONObject()
                        .put("sourceId", sourceId)
                        .put("kind", "playlist")
                        .put("id", playlistId)
                        .put("name", name)
                    val detail = remoteDetail(body) ?: return@runCatching emptyList()
                    val arr = detail.optJSONArray("tracks") ?: detail.optJSONArray("songs") ?: return@runCatching emptyList()
                    buildList {
                        for (i in 0 until arr.length()) {
                            val song = parseSongObject(arr.getJSONObject(i), sourceId)
                            if (song.id.isNotBlank() && song.title.isNotBlank()) add(song)
                        }
                    }
                }.getOrDefault(emptyList())
            }
            pluginEngine.fetchPlaylistDetail(sourceId, playlistId, name)
        }

    suspend fun fetchAlbumDetail(sourceId: String, albumId: String, name: String = "", artist: String = ""): AlbumDetailModel? =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                return@withContext runCatching {
                    val body = JSONObject()
                        .put("sourceId", sourceId)
                        .put("kind", "album")
                        .put("id", albumId)
                        .put("name", name)
                        .put("artist", artist)
                    val detail = remoteDetail(body) ?: return@runCatching null
                    val arr = detail.optJSONArray("songs") ?: detail.optJSONArray("tracks")
                    val cover = DirectHttp.normalizeHttpsUrl(detail.optString("coverUrl").ifBlank { detail.optString("cover") })
                    val tracks = buildList {
                        if (arr != null) {
                            for (i in 0 until arr.length()) {
                                val s = parseSongObject(arr.getJSONObject(i), sourceId)
                                add(if (s.coverUrl.isNullOrBlank()) s.copy(coverUrl = cover) else s)
                            }
                        }
                    }
                    AlbumDetailModel(
                        id = detail.optString("id").ifBlank { albumId },
                        sourceId = sourceId,
                        name = detail.optString("name").ifBlank { name },
                        artistName = detail.optString("artistName").ifBlank { artist.ifBlank { "未知歌手" } },
                        artistId = detail.optString("artistId", ""),
                        coverUrl = cover,
                        publishDate = detail.optString("publishDate", ""),
                        company = detail.optString("company", ""),
                        description = detail.optString("description", ""),
                        tracks = tracks,
                    )
                }.getOrNull()
            }
            pluginEngine.fetchAlbumDetail(sourceId, albumId, name, artist)
        }

    suspend fun fetchArtistDetail(sourceId: String, artistId: String, name: String): ArtistDetailModel? =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                return@withContext runCatching {
                    val body = JSONObject()
                        .put("sourceId", sourceId)
                        .put("kind", "artist")
                        .put("id", artistId)
                        .put("name", name)
                    val detail = remoteDetail(body) ?: return@runCatching null
                    val songsArr = detail.optJSONArray("hotSongs") ?: detail.optJSONArray("songs")
                    val hotSongs = buildList {
                        if (songsArr != null) {
                            for (i in 0 until songsArr.length()) add(parseSongObject(songsArr.getJSONObject(i), sourceId))
                        }
                    }
                    val albumsArr = detail.optJSONArray("albums")
                    val albums = buildList {
                        if (albumsArr != null) {
                            for (i in 0 until albumsArr.length()) parseAlbumObject(albumsArr.optJSONObject(i), sourceId)?.let { add(it) }
                        }
                    }
                    ArtistDetailModel(
                        id = detail.optString("id").ifBlank { artistId },
                        sourceId = detail.optString("sourceId").ifBlank { sourceId },
                        name = detail.optString("name").ifBlank { name },
                        avatarUrl = DirectHttp.normalizeHttpsUrl(detail.optString("avatarUrl").ifBlank { detail.optString("coverUrl") }),
                        briefDesc = detail.optString("briefDesc", ""),
                        musicSize = detail.optInt("musicSize", hotSongs.size),
                        albumSize = detail.optInt("albumSize", albums.size),
                        hotSongs = hotSongs,
                        albums = albums,
                    )
                }.getOrNull()
            }
            pluginEngine.fetchArtistDetail(sourceId, artistId, name)
        }

    suspend fun aggregateSearchSongs(keyword: String, sourceId: String = "aggregate"): List<SongModel> =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                return@withContext runCatching {
                    val body = JSONObject()
                        .put("keyword", keyword)
                        .put("type", "songs")
                        .put("limit", 25)
                        .put("offset", 0)
                    if (sourceId.isNotBlank() && !sourceId.equals("aggregate", true)) {
                        body.put("sourceIds", JSONArray().put(sourceId))
                    }
                    val root = request("POST", "/api/aggregate/search", body.toString())
                    val buckets = root.optJSONArray("results") ?: return@runCatching emptyList()
                    buildList {
                        for (b in 0 until buckets.length()) {
                            val bucket = buckets.getJSONObject(b)
                            val sid = bucket.optString("sourceId", "plugin")
                            val items = bucket.optJSONArray("items") ?: continue
                            for (i in 0 until items.length()) add(parseSongObject(items.getJSONObject(i), sid))
                        }
                    }
                }.getOrDefault(emptyList())
            }
            pluginEngine.searchSongs(keyword, sourceId)
        }

    suspend fun fetchTrackQualities(song: SongModel): TrackQualitiesModel = withContext(Dispatchers.IO) {
        val version = playbackGeneration.value
        val cached = pluginEngine.playbackCache.catalog(song)
        val info = when {
            cached != null -> cached
            remoteBridgeOnline -> {
                val body = JSONObject().put("song", songToJson(song))
                val root = requestMedia("/api/playback/qualities", body).second
                parseTrackQualitiesJson(root, song.sourceId)
            }
            else -> pluginEngine.getTrackQualities(song)
        }
        if (cached == null) pluginEngine.playbackCache.saveCatalog(version, song, info)
        pluginEngine.playbackCache.check(version)
        info.takeIf { it.sourceId.equals(song.sourceId, true) } ?: TrackQualitiesModel(song.sourceId)
    }

    fun discardAudio(song: SongModel) = pluginEngine.playbackCache.discard(song)

    suspend fun resolveAudioFull(
        song: SongModel,
        quality: String = "",
        allowQualityDowngrade: Boolean = true,
        allowCrossSourceFallback: Boolean = false,
    ): ResolvedAudioModel? = withContext(Dispatchers.IO) {
        val cache = pluginEngine.playbackCache
        val version = playbackGeneration.value
        val automatic = allowQualityDowngrade
        val alternate = automatic && allowCrossSourceFallback
        val resolved = try {
            if (remoteBridgeOnline) {
                // 远程票据由 Bridge 按会话缓存，每次请求都需校验服务端授权代次。
                val body = JSONObject()
                    .put("song", songToJson(song))
                    .put("preferHighestAvailable", automatic)
                    .put("allowQualityDowngrade", automatic)
                    .put("allowCrossSourceFallback", alternate)
                if (quality.isNotBlank()) body.put("quality", quality)
                val (code, root) = requestMedia("/api/playback/resolve", body, acceptErrorBody = true)
                if (code == 409) cache.invalidate()
                cache.check(version)
                val source = if (alternate) root.optCleanString("sourceId", song.sourceId) else song.sourceId
                val audio = parseAudioResponse(root, source, root.optCleanString("sourceName", source), quality,
                    remoteAccounts[source]?.loggedIn == true, normalizedBase, code)
                when {
                    audio.unavailable -> audio
                    !automatic && audio.qualityId != quality -> audioFailure(source, "quality_unsupported")
                    else -> validateResolvedAudioStream(audio, song.durationMs) ?: audioFailure(source, "network_error")
                }
            } else {
                val hit = if (!alternate) cache.stream(song, quality, automatic) else null
                hit ?: pluginEngine.resolveAudio(song, quality, alternate, automatic)?.also {
                    if (!alternate) cache.saveStream(version, song, quality, automatic, it)
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            audioFailure(song.sourceId, "network_error")
        }
        cache.check(version)
        resolved
    }

    suspend fun resolveAudio(song: SongModel, quality: String = ""): Pair<String, String>? =
        resolveAudioFull(song, quality)?.takeUnless { it.unavailable }?.let { it.url to it.qualityLabel }

    suspend fun resolveLyrics(song: SongModel): Triple<String?, String?, String?> = withContext(Dispatchers.IO) {
        if (remoteBridgeOnline) {
            return@withContext runCatching {
                val body = JSONObject().put("song", songToJson(song)).put("allowCommunityFallback", true)
                val lyr = requestMedia("/api/lyrics/resolve", body).second.optJSONObject("lyrics")
                    ?: return@runCatching Triple<String?, String?, String?>(null, null, null)
                val lrc = lyr.optJSONObject("main")?.optString("text")?.ifBlank { null }
                    ?: lyr.optString("lrc").ifBlank { null }
                Triple(lrc, lyr.optString("translation").ifBlank { null }, lyr.optString("romanization").ifBlank { null })
            }.getOrDefault(Triple(null, null, null))
        }
        pluginEngine.resolveLyrics(song)
    }

    suspend fun fetchComments(song: SongModel): List<CommentItemModel> = fetchCommentsWithTotal(song, "hot").first

    suspend fun fetchCommentsWithTotal(song: SongModel, sort: String = "hot"): Pair<List<CommentItemModel>, Long> =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                return@withContext runCatching {
                    val normalizedSort = if (sort.equals("latest", ignoreCase = true)) "latest" else "hot"
                    val body = JSONObject()
                        .put("song", songToJson(song))
                        .put("sort", normalizedSort)
                        .put("limit", 25)
                        .put("offset", 0)
                    val root = requestMedia("/api/comments", body).second
                    val arr = root.optJSONArray("items") ?: return@runCatching emptyList<CommentItemModel>() to 0L
                    val rawTotal = root.optLong("total", 0L).coerceAtLeast(0L)
                    val items = buildList {
                        for (i in 0 until arr.length()) {
                            val row = arr.getJSONObject(i)
                            val user = row.optJSONObject("user")
                            add(
                                CommentItemModel(
                                    id = row.optString("id"),
                                    nickname = user?.optString("nickname", "听友")?.ifBlank { "听友" } ?: "听友",
                                    content = row.optString("content"),
                                    likedCount = row.optInt("likedCount", 0),
                                    avatarUrl = DirectHttp.normalizeHttpsUrl(user?.optString("avatarUrl")?.ifBlank { null }),
                                    timeLabel = row.optString("timeStr", ""),
                                ),
                            )
                        }
                    }
                    items to maxOf(rawTotal, items.size.toLong())
                }.getOrDefault(emptyList<CommentItemModel>() to 0L)
            }
            pluginEngine.fetchCommentsWithTotal(song, sort)
        }

    suspend fun checkAppUpdate(currentVersion: String = "0.1.17", platform: String = "android"): AppUpdateInfoModel? =
        withContext(Dispatchers.IO) {
            if (remoteBridgeOnline) {
                val remote = runCatching {
                    val res = request("GET", "/api/update/check?platform=$platform&currentVersion=$currentVersion")
                    val latest = res.optString("latestVersion", currentVersion)
                    val releaseUrl = res.optString("releaseUrl", "https://github.com/Matrtex/Coda-Omni/releases")
                    val asset = res.optString("assetUrl", "").ifBlank { releaseUrl }
                    AppUpdateInfoModel(
                        currentVersion = currentVersion,
                        latestVersion = latest,
                        hasUpdate = res.optBoolean("hasUpdate", false),
                        releaseUrl = releaseUrl,
                        assetUrl = asset,
                        message = res.optString("message", "当前已是最新版本 v$currentVersion"),
                    )
                }.getOrNull()
                if (remote != null) return@withContext remote
            }
            pluginEngine.checkGithubReleaseUpdate(currentVersion, platform)
        }

    suspend fun pushSyncSnapshot(likedSongs: List<SongModel>): Boolean = withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) return@withContext false
        runCatching {
            val likedArr = JSONArray()
            likedSongs.forEach { likedArr.put(songToJson(it)) }
            val prefs = JSONObject()
                .put("preferredQuality", "lossless")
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
        if (!remoteBridgeOnline) return@withContext emptyList()
        runCatching {
            val root = request("GET", "/api/sync")
            val arr = root.optJSONObject("snapshot")?.optJSONArray("likedSongs") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) add(parseSongObject(arr.getJSONObject(i), "sync"))
            }
        }.getOrDefault(emptyList())
    }

    internal fun parseSongObject(s: JSONObject, fallbackSource: String): SongModel = parsePluginSong(s, fallbackSource)

    internal fun parsePlaylistObject(p: JSONObject?, fallbackSource: String): PlaylistItemModel? {
        if (p == null) return null
        val id = p.optString("id").trim()
        val name = p.optString("name").ifBlank { p.optString("title") }.trim()
        if (id.isEmpty() || name.isEmpty()) return null
        val srcId = p.optString("sourceId", fallbackSource).ifBlank { fallbackSource }
        val subscribed = p.optBoolean("isSubscribed", p.optBoolean("subscribed", false))
        val groupName = p.optString("groupName", "").ifBlank { if (subscribed) "收藏的歌单" else "创建的歌单" }
        return PlaylistItemModel(
            id = id,
            sourceId = srcId,
            sourceName = p.optString("sourceName", srcId).ifBlank { srcId },
            name = name,
            coverUrl = DirectHttp.normalizeHttpsUrl(p.optString("coverUrl").ifBlank { null }),
            copywriter = p.optString("copywriter", ""),
            trackCount = p.optInt("trackCount", 0),
            isPersonalized = p.optBoolean("isPersonalized", false),
            isCloud = p.optBoolean("isCloud", true),
            groupName = groupName,
            isSubscribed = subscribed,
        )
    }

    private fun parseAlbumObject(a: JSONObject?, fallbackSource: String): AlbumItemModel? {
        if (a == null) return null
        val id = a.optString("id").trim()
        val name = a.optString("name").ifBlank { a.optString("title") }.trim()
        if (id.isEmpty() || name.isEmpty()) return null
        return AlbumItemModel(
            id = id,
            sourceId = a.optString("sourceId", fallbackSource).ifBlank { fallbackSource },
            name = name,
            artistName = a.optString("artistName").ifBlank { "未知歌手" },
            coverUrl = DirectHttp.normalizeHttpsUrl(a.optString("coverUrl").ifBlank { null }),
            publishDate = a.optString("publishDate", ""),
            trackCount = a.optInt("trackCount", 0),
            artistId = a.optString("artistId", ""),
        )
    }

    private fun songToJson(song: SongModel): JSONObject = songToPluginJson(song)

    // 切歌时主动断开旧的桥接请求，让远端插件也能释放当前调用。
    internal suspend fun requestMedia(
        path: String,
        body: JSONObject,
        acceptErrorBody: Boolean = false,
    ): Pair<Int, JSONObject> = DirectHttp.awaitPluginRequest(currentCoroutineContext()[Job]) { onOpen ->
        val response = requestRaw("POST", path, body.toString(), onOpen = onOpen)
        if (!acceptErrorBody && response.first !in 200..299) error("HTTP ${response.first}")
        response
    }

    internal fun requestRaw(
        method: String,
        path: String,
        jsonBody: String? = null,
        connectTimeoutMs: Int = 8_000,
        readTimeoutMs: Int = 12_000,
        expectedBaseUrl: String? = null,
        onOpen: ((HttpURLConnection) -> Unit)? = null,
    ): Pair<Int, JSONObject> {
        val endpoint = normalizedBase
        if (endpoint.isBlank()) throw IllegalStateException("未配置远程 Bridge")
        if (expectedBaseUrl != null && expectedBaseUrl != endpoint) throw IllegalStateException("Bridge 地址已变化")
        val changingAccount = method == "POST" && (path.endsWith("/auth/logout") || path.endsWith("/auth/cookie") ||
            path.endsWith("/auth/password") || path.endsWith("/auth/sms/login"))
        if (changingAccount) pluginEngine.playbackCache.invalidate()
        val conn = (URL("$endpoint$path").openConnection() as HttpURLConnection).apply {
            requestMethod = method
            if (expectedBaseUrl != null) instanceFollowRedirects = false
            connectTimeout = connectTimeoutMs
            readTimeout = readTimeoutMs
            if (jsonBody != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
        }
        try {
            onOpen?.invoke(conn)
            if (jsonBody != null) conn.outputStream.use { it.write(jsonBody.toByteArray(Charsets.UTF_8)) }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() } ?: "{}"
            val parsed = runCatching { JSONObject(text) }.getOrDefault(JSONObject())
            if (code in 200..299 && method != "GET") {
                val authChanged = changingAccount ||
                    (path.endsWith("/auth/qr/poll") && parsed.optString("status") in listOf("success", "confirmed"))
                if (authChanged || path.startsWith("/api/plugins") || path.startsWith("/api/platforms/") ||
                    path == "/api/bootstrap/connect" || path == "/api/lx-sources"
                ) pluginEngine.playbackCache.invalidate()
            }
            return code to parsed
        } finally {
            conn.disconnect()
        }
    }

    internal fun request(
        method: String,
        path: String,
        jsonBody: String? = null,
        connectTimeoutMs: Int = 8_000,
        readTimeoutMs: Int = 12_000,
        expectedBaseUrl: String? = null,
    ): JSONObject {
        val (code, json) = requestRaw(method, path, jsonBody, connectTimeoutMs, readTimeoutMs, expectedBaseUrl)
        if (code !in 200..299) throw IllegalStateException("HTTP $code: $json")
        return json
    }
}
