// Android 与 Wear OS 共享的统一纯插件音乐引擎客户端：离线默认本机 QuickJS 沙盒按需执行已下载插件，在线兼容自托管 Bridge。

package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.ensureActive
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
    @Volatile internal var remoteCatalog: BootstrapCatalogModel? = null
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
            remoteCatalog = null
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

    internal val lxSources = pluginEngine.lxSources

    suspend fun installLxScript(code: String, filename: String = "custom-lx.js"): Boolean =
        importLxScript(code, filename).ok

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

    suspend fun fetchPlaylistDetail(sourceId: String, playlistId: String, name: String = ""): List<SongModel> {
        val reader = DetailReader(this, DetailTarget(sourceId, playlistId, name, DetailKind.PLAYLIST))
        val songs = mutableListOf<SongModel>()
        var offset = 0
        while (true) {
            val page = reader.read(offset)
            songs.addAll(page.songs)
            offset = page.next ?: break
        }
        return songs.distinctBy { it.songKey }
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

    private val warming = kotlinx.coroutines.sync.Mutex()

    suspend fun prefetchTrack(song: SongModel, quality: String = "") = withContext(Dispatchers.IO) {
        if (!song.localUri.isNullOrBlank() || !warming.tryLock()) return@withContext
        try {
            kotlinx.coroutines.withTimeoutOrNull(1500L) {
                val req = JSONObject().put("song", songToJson(song)).put("quality", quality)
                if (remoteBridgeOnline) {
                    requestMedia("/api/playback/prefetch", req)
                } else {
                    val host = pluginEngine.findHostForSource(song.sourceId)?.second ?: return@withTimeoutOrNull
                    if (host.supports(song.sourceId, "playback.audio@1", "prefetchTrack")) {
                        host.invoke(song.sourceId, "playback.audio@1", "prefetchTrack", JSONArray().put(req))
                    }
                }
            }
        } catch (_: Exception) {
            currentCoroutineContext().ensureActive()
        } finally {
            warming.unlock()
        }
        Unit
    }

    fun releaseStream(url: String?) {
        if (url == null || !url.endsWith("/index.m3u8") || releaseLocalStream(url)) return
        if (!forgetRemoteManifest(url)) return
        val endpoint = normalizedBase
        val path = url.removePrefix(endpoint)
        if (endpoint.isBlank() || !streamTicket.matches(path)) return
        kotlinx.coroutines.CoroutineScope(Dispatchers.IO).launch {
            runCatching { requestRaw("DELETE", path, connectTimeoutMs = 2000, readTimeoutMs = 2000, expectedBaseUrl = endpoint) }
        }
    }

    fun discardAudio(song: SongModel) = pluginEngine.playbackCache.discard(song)

    suspend fun resolveAudioFull(
        song: SongModel,
        quality: String = "",
        allowQualityDowngrade: Boolean = true,
        allowCrossSourceFallback: Boolean = false,
    ): ResolvedAudioModel? {
        var candidate: String? = null
        return try {
            withContext(Dispatchers.IO) {
                val cache = pluginEngine.playbackCache
                val version = playbackGeneration.value
                val automatic = allowQualityDowngrade
                val alternate = automatic && allowCrossSourceFallback
                val resolved = try {
                    if (remoteBridgeOnline) {
                        // 远程票据由 Bridge 按会话缓存，每次请求都需校验服务端授权代次。
                        val body = JSONObject()
                            .put("song", songToJson(song))
                            .put("preferHighestAvailable", automatic && quality.isBlank())
                            .put("allowQualityDowngrade", automatic)
                            .put("allowCrossSourceFallback", alternate)
                        if (quality.isNotBlank()) body.put("quality", quality)
                        val endpoint = normalizedBase
                        val (code, root) = requestMedia("/api/playback/resolve", body, acceptErrorBody = true)
                        if (code == 409) cache.invalidate()
                        cache.check(version)
                        val source = if (alternate) root.optCleanString("sourceId", song.sourceId) else song.sourceId
                        val audio = parseAudioResponse(root, source, root.optCleanString("sourceName", source), quality,
                            remoteAccounts[source]?.loggedIn == true, endpoint, code)
                        if (!audio.unavailable && isStreamRoute(audio.url)) {
                            if (!registerRemoteManifest(audio.url) {
                                remoteBridgeOnline && normalizedBase == endpoint && playbackGeneration.value == version
                            }) return@withContext audioFailure(source)
                            // 注册成功后立刻登记 candidate，避免后续挂起点响应取消时泄露迟到票据。
                            candidate = audio.url
                        }
                        when {
                            audio.unavailable -> audio
                            !automatic && audio.qualityId != quality -> {
                                releaseStream(audio.url)
                                candidate = null
                                audioFailure(source, "quality_unsupported")
                            }
                            else -> validateResolvedAudioStream(audio, song.durationMs) ?: run {
                                releaseStream(audio.url)
                                candidate = null
                                audioFailure(source, "network_error")
                            }
                        }
                    } else {
                        val hit = if (!alternate) cache.stream(song, quality, automatic) else null
                        val scope = pluginEngine.audioScope(song.sourceId)
                        hit ?: pluginEngine.resolveAudio(song, quality, alternate, automatic)?.let { audio ->
                            val sameAccount = !alternate && scope == pluginEngine.audioScope(song.sourceId)
                            audio.copy(cacheAccountScope = scope.takeIf { sameAccount }.orEmpty())
                        }?.also {
                            if (!alternate) cache.saveStream(version, song, quality, automatic, it)
                        }
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    audioFailure(song.sourceId, "network_error")
                }
                candidate = resolved?.url
                cache.check(version)
                resolved
            }
        } catch (e: CancellationException) {
            releaseStream(candidate)
            throw e
        }
    }

    suspend fun resolveAudio(song: SongModel, quality: String = ""): Pair<String, String>? =
        resolveAudioFull(song, quality)?.takeUnless { it.unavailable }?.let {
            // 仅返回地址的旧播放器无法对 HLS 子请求逐项授权。
            if (isStreamRoute(it.url)) { releaseStream(it.url); null } else it.url to it.qualityLabel
        }

    suspend fun loadLyricPayload(song: SongModel): LyricPayload = withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) return@withContext pluginEngine.loadLyricPayload(song)
        val body = JSONObject().put("song", songToJson(song)).put("allowCommunityFallback", true)
        val response = requestMedia("/api/lyrics/resolve", body).second
        check(response.has("lyrics") && response.isNull("error") && response.optBoolean("ok", true)) { "歌词响应异常" }
        LyricPayload.extract(response)
    }

    suspend fun resolveLyrics(song: SongModel): Triple<String?, String?, String?> =
        runCatching { loadLyricPayload(song) }.getOrElse {
            currentCoroutineContext().ensureActive()
            LyricPayload()
        }.let { Triple(it.main, it.translation, it.romanization) }

    suspend fun fetchComments(song: SongModel): List<CommentItemModel> = fetchCommentsWithTotal(song, "hot").first

    suspend fun fetchCommentsWithTotal(song: SongModel, sort: String = "hot"): Pair<List<CommentItemModel>, Long> =
        fetchCommentPage(song, sort).let { it.items to (it.total ?: it.items.size.toLong()) }

    internal val accountVersion = java.util.concurrent.atomic.AtomicLong()
    val commentSession: String
        get() = "$remoteBridgeOnline:$baseUrl:${accountVersion.get()}"

    suspend fun fetchCommentPage(
        song: SongModel,
        sort: String = "hot",
        offset: Int = 0,
        countOnly: Boolean = false,
        allowCrossSourceFallback: Boolean = true,
        pinnedSource: String? = null,
    ): CommentPage = withContext(Dispatchers.IO) {
        LocalDiagnostics.record(DiagnosticEvent.COMMENTS_PAGE, remoteBridgeOnline, cursor = offset)
        val query = CommentQuery(if (sort.equals("latest", true)) "latest" else "hot", offset, countOnly)
        val allowFallback = allowCrossSourceFallback && pinnedSource != song.sourceId
        if (!remoteBridgeOnline) {
            return@withContext pluginEngine.commentPage(song, query, allowFallback, pinnedSource)
        }
        // POST 保留插件的扩展曲目标识，计数和正文使用同一路由。
        val body = JSONObject().put("song", songToJson(song)).put("sort", query.sort)
            .put("limit", query.limit).put("offset", query.offset)
            .put("countOnly", countOnly).put("allowCrossSourceFallback", allowFallback)
        val root = requestMedia("/api/comments", body).second
        val source = root.optCleanString("matchedSourceId").ifBlank { root.optCleanString("sourceId", song.sourceId) }
        parseCommentPage(root, query, source, baseUrl)
    }

    suspend fun checkAppUpdate(currentVersion: String = "0.1.22", platform: String = "android"): AppUpdateInfoModel? =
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
            music = p.summaryMusicInfo(),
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
            if (expectedBaseUrl != null || path.startsWith("/api/playback/")) instanceFollowRedirects = false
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
