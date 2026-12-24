// Android 端本地纯插件引擎媒体编排扩展：推荐聚合洗牌、热搜、搜歌、严格单源音频解析、歌词/评论/详情与资料库解析。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

private const val ENGINE_FEED_TIMEOUT_MS = 10_000L
private const val ENGINE_FALLBACK_TIMEOUT_MS = 5_000L

suspend fun LocalPluginEngine.fetchHotSearchKeywords(sourceId: String = "aggregate"): List<String> = coroutineScope {
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val seen = LinkedHashSet<String>()
    val batches = targets.map { (rec, host) ->
        async(Dispatchers.IO) {
            if (!host.hasCapability(rec.sourceId, "explore@1")) return@async emptyList<String>()
            withTimeoutOrNull(4_500L) {
                val raw = runCatching { host.invoke(rec.sourceId, "explore@1", "getHotKeywords", JSONArray()) }.getOrNull()
                val arr = when (raw) {
                    is JSONArray -> raw
                    is JSONObject -> raw.optJSONArray("keywords") ?: raw.optJSONArray("items")
                    else -> null
                } ?: return@withTimeoutOrNull emptyList()
                buildList {
                    for (i in 0 until arr.length()) {
                        val kw = (arr.optJSONObject(i)?.optCleanString("keyword") ?: arr.optString(i)).trim()
                        if (kw.isNotEmpty() && !kw.equals("null", true)) add(kw)
                    }
                }
            }.orEmpty()
        }
    }.awaitAll()
    batches.forEach { it.forEach { kw -> seen.add(kw) } }
    seen.toMutableList().apply { shuffle() }.take(24)
}

suspend fun LocalPluginEngine.fetchRecommendBundle(pluginId: String? = null): RecommendBundleModel = coroutineScope {
    val hosts = enabledHosts()
    val filter = pluginId?.trim().orEmpty()
    val targets = if (filter.isEmpty() || filter.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(filter, true) || it.first.id.equals(filter, true) }
    }

    val perSource = targets.map { (rec, host) ->
        async(Dispatchers.IO) {
            withTimeoutOrNull(ENGINE_FEED_TIMEOUT_MS) {
                val res: JSONObject = when {
                    host.hasCapability(rec.sourceId, "recommendations@1") -> runCatching {
                        host.invoke(rec.sourceId, "recommendations@1", "getRecommendations", JSONArray()) as? JSONObject
                    }.getOrNull()
                    host.hasCapability(rec.sourceId, "explore@1") -> runCatching {
                        host.invoke(rec.sourceId, "explore@1", "getRecommend", JSONArray()) as? JSONObject
                    }.getOrNull()
                    host.hasCapability(rec.sourceId, "recommend@1") -> runCatching {
                        host.invoke(rec.sourceId, "recommend@1", "getHome", JSONArray()) as? JSONObject
                    }.getOrNull()
                    else -> null
                } ?: return@withTimeoutOrNull null

                val tList = res.optJSONArray("tracks")?.let { arr ->
                    buildList { for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) } }.shuffled()
                } ?: res.optJSONArray("songs")?.let { arr ->
                    buildList { for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) } }.shuffled()
                }.orEmpty()

                val pPersonal = mutableListOf<PlaylistItemModel>()
                val pPublic = mutableListOf<PlaylistItemModel>()
                res.optJSONArray("playlists")?.let { pArr ->
                    for (i in 0 until pArr.length()) {
                        val pl = parsePluginPlaylist(pArr.optJSONObject(i), rec) ?: continue
                        if (pl.isPersonalized) pPersonal.add(pl) else pPublic.add(pl)
                    }
                }

                val aList = res.optJSONArray("albums")?.let { aArr ->
                    buildList { for (i in 0 until aArr.length()) parsePluginAlbum(aArr.optJSONObject(i), rec.sourceId)?.let { add(it) } }.shuffled()
                }.orEmpty()
                Triple(tList, pPersonal to pPublic, aList)
            }
        }
    }.awaitAll().filterNotNull()

    val trackBuckets = perSource.map { it.first }.filter { it.isNotEmpty() }
    val personalPlaylists = perSource.flatMap { it.second.first }
    val publicPlaylistBuckets = perSource.map { it.second.second.shuffled() }.filter { it.isNotEmpty() }
    val albumBuckets = perSource.map { it.third }.filter { it.isNotEmpty() }

    RecommendBundleModel(
        tracks = interleaveBuckets(trackBuckets).take(48),
        playlists = (personalPlaylists + interleaveBuckets(publicPlaylistBuckets)).take(30),
        albums = interleaveBuckets(albumBuckets).take(24),
    )
}

suspend fun LocalPluginEngine.searchSongs(keyword: String, sourceId: String = "aggregate"): List<SongModel> = coroutineScope {
    val kw = keyword.trim()
    if (kw.isEmpty()) return@coroutineScope emptyList()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        enabledHosts()
    } else {
        // 单源检索也用于评论回退，不要为每个候选重新等待全部沙盒。
        listOfNotNull(findHostForSource(sourceId))
    }
    val buckets = targets.map { (rec, host) ->
        async(Dispatchers.IO) {
            if (!host.hasCapability(rec.sourceId, "search@1")) return@async emptyList()
            withTimeoutOrNull(ENGINE_FEED_TIMEOUT_MS) {
                val res = runCatching {
                    host.invoke(rec.sourceId, "search@1", "searchSongs", JSONArray().put(kw).put(20).put(0)) as? JSONObject
                }.getOrNull() ?: runCatching {
                    val query = JSONObject().put("keyword", kw).put("type", "songs").put("limit", 20).put("offset", 0)
                    host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
                }.getOrNull() ?: return@withTimeoutOrNull emptyList()
                val arr = res.optJSONArray("items") ?: res.optJSONArray("songs") ?: return@withTimeoutOrNull emptyList()
                buildList {
                    for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
                }
            }.orEmpty()
        }
    }.awaitAll().filter { it.isNotEmpty() }
    interleaveBuckets(buckets)
}

suspend fun LocalPluginEngine.resolveAudio(
    song: SongModel,
    quality: String = "lossless",
    allowCrossSourceFallback: Boolean = false,
    allowQualityDowngrade: Boolean = true,
): ResolvedAudioModel? {
    val normQ = quality.trim().ifEmpty { "lossless" }
    var primaryResult: ResolvedAudioModel? = null
    val primaryPair = findHostForSource(song.sourceId)
    if (primaryPair == null) {
        if (!allowCrossSourceFallback) {
            return ResolvedAudioModel(
                url = "",
                qualityLabel = "暂不可播",
                unavailable = true,
                unavailableReason = "source_not_installed",
                unavailableMessage = "尚未安装来源平台插件「${song.sourceId}」",
                sourceName = song.sourceId,
            )
        }
    } else {
        val (rec, host) = primaryPair
        if (host.hasCapability(rec.sourceId, "playback.audio@1")) {
            primaryResult = withTimeoutOrNull(ENGINE_FALLBACK_TIMEOUT_MS) {
                invokeResolveAudio(
                    host = host,
                    sourceId = rec.sourceId,
                    sourceName = rec.name,
                    song = song,
                    quality = normQ,
                    allowStandardFallback = allowQualityDowngrade,
                    targetDurationMs = song.durationMs,
                )
            }
        }
        if (!allowCrossSourceFallback) {
            return primaryResult ?: ResolvedAudioModel(
                url = "",
                qualityLabel = "暂不可播",
                unavailable = true,
                unavailableReason = "unavailable",
                unavailableMessage = "${rec.name} 暂未返回可播音源（可能需要会员、登录或版权受限）",
                sourceName = rec.name,
            )
        }
    }
    if (primaryResult != null && !primaryResult.unavailable && !primaryResult.isTrial) return primaryResult

    // 仅当显式开启 allowCrossSourceFallback 时才允许跨源检索替换
    val primaryArtist = song.artistText.substringBefore('/').trim()
    val query = if (primaryArtist.isBlank() || primaryArtist == "未知歌手") song.title else "${song.title} $primaryArtist"
    val others = enabledHosts().filter { (rec, host) ->
        !rec.sourceId.equals(song.sourceId, true) &&
            host.hasCapability(rec.sourceId, "search@1") &&
            host.hasCapability(rec.sourceId, "playback.audio@1")
    }
    val ranked = coroutineScope {
        others.map { (rec, host) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(3_200L) {
                    val cands = searchSongs(query, rec.sourceId)
                    val best = cands.take(8)
                        .mapNotNull { c -> scoreCrossMatchCandidate(song, rec.sourceId, c)?.let { it to c } }
                        .maxByOrNull { it.first }
                        ?: return@withTimeoutOrNull null
                    Triple(best.first, rec to host, best.second)
                }
            }
        }.awaitAll().filterNotNull().sortedByDescending { it.first }
    }
    val officialCandidates = ranked.filter { it.first >= 200 }
    val ugcCandidates = ranked.filter { it.first < 200 }

    suspend fun resolveFirstFull(batch: List<Triple<Int, Pair<InstalledLocalPlugin, QuickJsPluginHost>, SongModel>>): ResolvedAudioModel? {
        if (batch.isEmpty()) return null
        return coroutineScope {
            batch.map { (score, pair, hit) ->
                async(Dispatchers.IO) {
                    withTimeoutOrNull(3_500L) {
                        val dur = if (song.durationMs > 0L) song.durationMs else hit.durationMs
                        invokeResolveAudio(
                            host = pair.second,
                            sourceId = pair.first.sourceId,
                            sourceName = pair.first.name,
                            song = hit,
                            quality = normQ,
                            allowStandardFallback = false,
                            targetDurationMs = dur,
                        )?.takeIf { !it.unavailable && !it.isTrial }?.let { score to it }
                    }
                }
            }.awaitAll().filterNotNull().maxByOrNull { it.first }?.second
        }
    }

    return resolveFirstFull(officialCandidates)
        ?: resolveFirstFull(ugcCandidates.take(2))
        ?: primaryResult
}

private suspend fun invokeResolveAudio(
    host: QuickJsPluginHost,
    sourceId: String,
    sourceName: String,
    song: SongModel,
    quality: String,
    allowStandardFallback: Boolean = true,
    targetDurationMs: Long = 0L,
): ResolvedAudioModel? {
    val songObj = songToPluginJson(song)
    val tiers = buildList {
        add(quality)
        if (allowStandardFallback && quality != "standard") add("standard")
    }
    var res: JSONObject? = null
    var resolvedTier = quality
    var lastUnavailable: ResolvedAudioModel? = null
    for (tier in tiers) {
        currentCoroutineContext().ensureActive()
        val cand = runCatching {
            host.invoke(sourceId, "playback.audio@1", "getAudioSource", JSONArray().put(songObj).put(tier)) as? JSONObject
        }.getOrNull() ?: runCatching {
            currentCoroutineContext().ensureActive()
            host.invoke(
                sourceId,
                "playback.audio@1",
                "resolve",
                JSONArray().put(songObj).put(JSONObject().put("quality", tier)),
            ) as? JSONObject
        }.getOrNull()
        if (cand != null && cand.optBoolean("unavailable", false)) {
            lastUnavailable = ResolvedAudioModel(
                url = "",
                qualityLabel = "暂不可播",
                unavailable = true,
                unavailableReason = cand.optCleanString("reason", "unavailable"),
                unavailableMessage = cand.optCleanString("message").ifBlank { "$sourceName 暂不可播放该曲目" },
                sourceName = sourceName,
            )
            continue
        }
        if (cand != null && cand.optString("url").trim().isNotEmpty()) {
            resolvedTier = tier
            res = cand
            break
        }
    }
    if (res == null) return lastUnavailable
    val url = res.optString("url").trim()
    if (url.isEmpty()) return lastUnavailable
    val isTrial = res.isTrialAudio()
    val q = res.resolvedQualityId(resolvedTier)
    val br = if (res.has("bitrate")) res.optDouble("bitrate", 0.0) else null
    val label = if (isTrial) "试听片段 · 30s" else MusicFormatters.formatQualityLabel(q, br)
    val headers = linkedMapOf<String, String>()
    res.optJSONObject("headers")?.let { hObj ->
        val ks = hObj.keys()
        while (ks.hasNext()) {
            val k = ks.next()
            val v = hObj.optString(k)
            if (v.isNotEmpty()) headers[k] = v
        }
    }
    val rawModel = ResolvedAudioModel(
        url = url,
        qualityLabel = label,
        headers = headers,
        isTrial = isTrial,
        qualityId = q,
        sourceName = sourceName,
    )
    val effDur = if (targetDurationMs > 0L) targetDurationMs else song.durationMs
    currentCoroutineContext().ensureActive()
    return validateResolvedAudioStream(rawModel, effDur) ?: lastUnavailable
}

suspend fun LocalPluginEngine.resolveLyrics(song: SongModel): Triple<String?, String?, String?> {
    val pair = findHostForSource(song.sourceId)
    if (pair != null) {
        val (rec, host) = pair
        if (host.hasCapability(rec.sourceId, "lyrics@1")) {
            val res = runCatching {
                host.invoke(rec.sourceId, "lyrics@1", "getLyrics", JSONArray().put(songToPluginJson(song))) as? JSONObject
            }.getOrNull()
            currentCoroutineContext().ensureActive()
            if (res != null) {
                val main = res.optJSONObject("main")?.optString("text")?.ifBlank { null }
                    ?: res.optString("lrc").ifBlank { null }
                val trans = res.optString("translation").ifBlank { null }
                val roman = res.optString("romanization").ifBlank { null }
                if (!main.isNullOrBlank()) return Triple(main, trans, roman)
            }
        }
    }
    // 通用开源 LRCLIB 社区兜底歌词
    val qTitle = URLEncoder.encode(song.title, "UTF-8")
    val qArtist = URLEncoder.encode(song.artistText.substringBefore('/').trim(), "UTF-8")
    currentCoroutineContext().ensureActive()
    val resp = DirectHttp.awaitPluginRequest(currentCoroutineContext()[Job]) { onOpen ->
        DirectHttp.send(
            method = "GET",
            url = "https://lrclib.net/api/get?track_name=$qTitle&artist_name=$qArtist",
            contentType = null,
            bodyBytes = null,
            readTimeoutMs = 12_000,
            onOpen = onOpen,
        )
    }
    val json = resp?.jsonOrNull()
    val synced = json?.optString("syncedLyrics")?.ifBlank { null } ?: json?.optString("plainLyrics")?.ifBlank { null }
    return Triple(synced, null, null)
}

suspend fun LocalPluginEngine.fetchCommentsWithTotal(song: SongModel, sort: String = "hot"): Pair<List<CommentItemModel>, Long> {
    val normSort = if (sort.equals("latest", true)) "latest" else "hot"
    val pair = findHostForSource(song.sourceId)
    if (pair != null) {
        val (rec, host) = pair
        if (host.hasCapability(rec.sourceId, "coda.comments@1") || host.hasCapability(rec.sourceId, "comments@1")) {
            val parsed = withTimeoutOrNull(ENGINE_FALLBACK_TIMEOUT_MS) { invokeComments(host, rec.sourceId, song, normSort) }
            if (parsed != null && (parsed.first.isNotEmpty() || parsed.second > 0L)) return parsed
        }
    }
    currentCoroutineContext().ensureActive()
    val query = "${song.title} ${song.artistText.substringBefore('/').trim()}".trim()
    val others = enabledHosts().filter { (rec, host) ->
        !rec.sourceId.equals(song.sourceId, true) &&
            (host.hasCapability(rec.sourceId, "coda.comments@1") || host.hasCapability(rec.sourceId, "comments@1")) &&
            host.hasCapability(rec.sourceId, "search@1")
    }
    return coroutineScope {
        others.map { (rec, host) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(ENGINE_FALLBACK_TIMEOUT_MS) {
                    val cand = searchSongs(query, rec.sourceId).firstOrNull() ?: return@withTimeoutOrNull null
                    invokeComments(host, rec.sourceId, cand, normSort).takeIf { it.first.isNotEmpty() }
                }
            }
        }.awaitAll().firstOrNull { it != null } ?: (emptyList<CommentItemModel>() to 0L)
    }
}

private suspend fun invokeComments(
    host: QuickJsPluginHost,
    sourceId: String,
    song: SongModel,
    sort: String,
): Pair<List<CommentItemModel>, Long> {
    val songObj = songToPluginJson(song)
    val res = if (host.hasCapability(sourceId, "coda.comments@1")) {
        runCatching {
            host.invoke(sourceId, "coda.comments@1", "getComments", JSONArray().put(songObj).put(sort).put(0).put(25)) as? JSONObject
        }.getOrNull()
    } else {
        runCatching {
            host.invoke(sourceId, "comments@1", "getSongComments", JSONArray().put(songObj).put(25).put(0)) as? JSONObject
        }.getOrNull() ?: runCatching {
            val opts = JSONObject().put("sort", sort).put("limit", 25).put("offset", 0)
            host.invoke(sourceId, "comments@1", "getComments", JSONArray().put(songObj).put(opts)) as? JSONObject
        }.getOrNull()
    } ?: return emptyList<CommentItemModel>() to 0L
    val arr = res.optJSONArray("items") ?: return emptyList<CommentItemModel>() to 0L
    val total = res.optLong("total", 0L).coerceAtLeast(0L)
    val items = buildList {
        for (i in 0 until arr.length()) {
            val row = arr.optJSONObject(i) ?: continue
            val u = row.optJSONObject("user")
            val timeStr = row.optString("timeStr").ifBlank {
                val ms = row.optLong("time", 0L)
                if (ms > 0L) DirectHttp.formatCnDateFromMs(ms) else ""
            }
            add(
                CommentItemModel(
                    id = row.optString("id"),
                    nickname = u?.optString("nickname")?.ifBlank { "听友" } ?: "听友",
                    content = row.optString("content"),
                    likedCount = row.optInt("likedCount", 0),
                    avatarUrl = DirectHttp.normalizeHttpsUrl(u?.optString("avatarUrl")?.ifBlank { null }),
                    timeLabel = timeStr,
                ),
            )
        }
    }
    return items to maxOf(total, items.size.toLong())
}

suspend fun LocalPluginEngine.fetchSourceLibrary(sourceId: String): Pair<List<PlaylistItemModel>, List<SongModel>> {
    val (rec, host) = findHostForSource(sourceId) ?: return emptyList<PlaylistItemModel>() to emptyList()
    if (!host.hasCapability(rec.sourceId, "library@1")) return emptyList<PlaylistItemModel>() to emptyList()
    val res = runCatching { host.invoke(rec.sourceId, "library@1", "getUserLibrary", JSONArray()) as? JSONObject }.getOrNull()
        ?: return emptyList<PlaylistItemModel>() to emptyList()
    val playlists = buildList {
        val arr = res.optJSONArray("playlists")
        if (arr != null) {
            for (i in 0 until arr.length()) {
                parsePluginPlaylist(arr.optJSONObject(i), rec)?.let { add(it) }
            }
        }
    }
    val liked = buildList {
        val arr = res.optJSONArray("likedSongs")
        if (arr != null) {
            for (i in 0 until arr.length()) {
                arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
            }
        }
    }
    return playlists to liked
}

suspend fun LocalPluginEngine.fetchPlaylistDetail(
    sourceId: String,
    playlistId: String,
    name: String = "",
): List<SongModel> {
    val (rec, host) = findHostForSource(sourceId) ?: return emptyList()
    val entity = JSONObject().put("id", playlistId).put("sourceId", rec.sourceId).put("name", name)
    val res = when {
        host.hasCapability(rec.sourceId, "catalog@1") -> runCatching {
            host.invoke(rec.sourceId, "catalog@1", "getPlaylistDetail", JSONArray().put(entity)) as? JSONObject
        }.getOrNull()
        host.hasCapability(rec.sourceId, "playlist@1") -> runCatching {
            host.invoke(rec.sourceId, "playlist@1", "getPlaylistDetail", JSONArray().put(playlistId)) as? JSONObject
        }.getOrNull()
        host.hasCapability(rec.sourceId, "detail@1") -> runCatching {
            host.invoke(rec.sourceId, "detail@1", "getPlaylistDetail", JSONArray().put(playlistId)) as? JSONObject
        }.getOrNull()
        else -> null
    }
    val arr = res?.optJSONArray("tracks")
        ?: res?.optJSONArray("songs")
        ?: res?.optJSONArray("items")
        ?: res?.optJSONObject("playlist")?.optJSONArray("tracks")
        ?: res?.optJSONObject("result")?.optJSONArray("tracks")
    if (arr != null && arr.length() > 0) {
        return buildList {
            for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
        }
    }
    // 若歌单详情暂为空且为当前用户的红心歌单，尝试从资料库喜欢列表兜底返回
    if (host.hasCapability(rec.sourceId, "library@1") && name.contains("喜欢")) {
        val liked = fetchSourceLibrary(rec.sourceId).second
        if (liked.isNotEmpty()) return liked
    }
    return emptyList()
}

suspend fun LocalPluginEngine.fetchAlbumDetail(
    sourceId: String,
    albumId: String,
    name: String = "",
    artist: String = "",
): AlbumDetailModel? {
    val pair = findHostForSource(sourceId)
    if (pair != null && pair.second.hasCapability(pair.first.sourceId, "catalog@1")) {
        val res = withTimeoutOrNull(ENGINE_FEED_TIMEOUT_MS) {
            runCatching {
                val entity = JSONObject().put("id", albumId).put("sourceId", pair.first.sourceId).put("name", name).put("artist", artist)
                pair.second.invoke(pair.first.sourceId, "catalog@1", "getAlbumDetail", JSONArray().put(entity)) as? JSONObject
            }.getOrNull()
        }
        if (res != null) return parseAlbumDetailJson(res, pair.first.sourceId, albumId, name, artist)
    }
    val others = enabledHosts().filter { !it.first.sourceId.equals(sourceId, true) && it.second.hasCapability(it.first.sourceId, "catalog@1") }
    return coroutineScope {
        others.map { (rec, host) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(ENGINE_FALLBACK_TIMEOUT_MS) {
                    val entity = JSONObject().put("id", "").put("sourceId", rec.sourceId).put("name", name).put("artist", artist)
                    val res = runCatching { host.invoke(rec.sourceId, "catalog@1", "getAlbumDetail", JSONArray().put(entity)) as? JSONObject }.getOrNull()
                    res?.let { parseAlbumDetailJson(it, rec.sourceId, albumId, name, artist) }
                }
            }
        }.awaitAll().firstOrNull { it != null }
    }
}

suspend fun LocalPluginEngine.fetchArtistDetail(sourceId: String, artistId: String, name: String): ArtistDetailModel? {
    val pair = findHostForSource(sourceId)
    if (pair != null && pair.second.hasCapability(pair.first.sourceId, "catalog@1")) {
        val res = withTimeoutOrNull(ENGINE_FEED_TIMEOUT_MS) {
            runCatching {
                val entity = JSONObject().put("id", artistId).put("sourceId", pair.first.sourceId).put("name", name)
                pair.second.invoke(pair.first.sourceId, "catalog@1", "getArtistDetail", JSONArray().put(entity)) as? JSONObject
            }.getOrNull()
        }
        if (res != null) return parseArtistDetailJson(res, pair.first.sourceId, artistId, name)
    }
    val others = enabledHosts().filter { !it.first.sourceId.equals(sourceId, true) && it.second.hasCapability(it.first.sourceId, "catalog@1") }
    return coroutineScope {
        others.map { (rec, host) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(ENGINE_FALLBACK_TIMEOUT_MS) {
                    val entity = JSONObject().put("id", "").put("sourceId", rec.sourceId).put("name", name)
                    val res = runCatching { host.invoke(rec.sourceId, "catalog@1", "getArtistDetail", JSONArray().put(entity)) as? JSONObject }.getOrNull()
                    res?.let { parseArtistDetailJson(it, rec.sourceId, artistId, name) }
                }
            }
        }.awaitAll().firstOrNull { it != null }
    }
}

fun LocalPluginEngine.checkGithubReleaseUpdate(currentVersion: String, platform: String = "android"): AppUpdateInfoModel {
    val fallbackUrl = "https://github.com/Matrtex/Coda-Omni/releases"
    val resp = DirectHttp.get(
        "https://api.github.com/repos/Matrtex/Coda-Omni/releases/latest",
        headers = mapOf("Accept" to "application/vnd.github+json"),
    ) ?: return AppUpdateInfoModel(currentVersion, currentVersion, false, fallbackUrl, fallbackUrl, "检查更新失败：网络不可达")
    val json = resp.jsonOrNull()
        ?: return AppUpdateInfoModel(currentVersion, currentVersion, false, fallbackUrl, fallbackUrl, "检查更新失败")
    val latest = json.optString("tag_name", currentVersion).trimStart('v', 'V').ifEmpty { currentVersion }
    val releaseUrl = json.optString("html_url", fallbackUrl).ifBlank { fallbackUrl }
    var assetUrl = releaseUrl
    val assets = json.optJSONArray("assets")
    if (assets != null) {
        for (i in 0 until assets.length()) {
            val a = assets.optJSONObject(i) ?: continue
            val n = a.optString("name").lowercase()
            if (platform == "android" && n.endsWith(".apk")) {
                assetUrl = a.optString("browser_download_url", releaseUrl)
                break
            }
        }
    }
    val hasUpdate = PluginZipInstaller.compareSemver(latest, currentVersion) > 0
    val msg = if (hasUpdate) "发现新版本 v$latest（当前 v$currentVersion）" else "当前已是最新版本 v$currentVersion"
    return AppUpdateInfoModel(currentVersion, latest, hasUpdate, releaseUrl, assetUrl, msg)
}
