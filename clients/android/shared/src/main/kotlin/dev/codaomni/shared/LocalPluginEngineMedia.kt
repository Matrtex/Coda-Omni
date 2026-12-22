// Android 端本地纯插件引擎媒体编排扩展：推荐聚合洗牌、热搜、搜歌、试听自动跨源换源、歌词/评论/详情与资料库解析。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

suspend fun LocalPluginEngine.fetchHotSearchKeywords(sourceId: String = "aggregate"): List<String> {
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val seen = LinkedHashSet<String>()
    for ((rec, host) in targets) {
        if (!host.hasCapability(rec.sourceId, "explore@1")) continue
        val raw = runCatching { host.invoke(rec.sourceId, "explore@1", "getHotKeywords", JSONArray()) }.getOrNull()
        val arr = when (raw) {
            is JSONArray -> raw
            is JSONObject -> raw.optJSONArray("keywords") ?: raw.optJSONArray("items")
            else -> null
        } ?: continue
        for (i in 0 until arr.length()) {
            val kw = (arr.optJSONObject(i)?.optString("keyword") ?: arr.optString(i)).trim()
            if (kw.isNotEmpty()) seen.add(kw)
        }
    }
    return seen.toMutableList().apply { shuffle() }.take(24)
}

suspend fun LocalPluginEngine.fetchRecommendBundle(pluginId: String? = null): RecommendBundleModel {
    val hosts = enabledHosts()
    val filter = pluginId?.trim().orEmpty()
    val targets = if (filter.isEmpty() || filter.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(filter, true) || it.first.id.equals(filter, true) }
    }
    val trackBuckets = mutableListOf<List<SongModel>>()
    val personalPlaylists = mutableListOf<PlaylistItemModel>()
    val publicPlaylists = mutableListOf<PlaylistItemModel>()
    val albumBuckets = mutableListOf<List<AlbumItemModel>>()

    for ((rec, host) in targets) {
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
        } ?: continue

        val tArr = res.optJSONArray("tracks") ?: res.optJSONArray("songs")
        if (tArr != null) {
            val list = buildList {
                for (i in 0 until tArr.length()) {
                    tArr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
                }
            }.shuffled()
            if (list.isNotEmpty()) trackBuckets.add(list)
        }
        val pArr = res.optJSONArray("playlists")
        if (pArr != null) {
            for (i in 0 until pArr.length()) {
                val pl = parsePluginPlaylist(pArr.optJSONObject(i), rec) ?: continue
                if (pl.isPersonalized) personalPlaylists.add(pl) else publicPlaylists.add(pl)
            }
        }
        val aArr = res.optJSONArray("albums")
        if (aArr != null) {
            val list = buildList {
                for (i in 0 until aArr.length()) {
                    parsePluginAlbum(aArr.optJSONObject(i), rec.sourceId)?.let { add(it) }
                }
            }.shuffled()
            if (list.isNotEmpty()) albumBuckets.add(list)
        }
    }

    val tracks = interleaveBuckets(trackBuckets).take(48)
    val playlists = (personalPlaylists + publicPlaylists.shuffled()).take(30)
    val albums = interleaveBuckets(albumBuckets).take(24)
    return RecommendBundleModel(tracks = tracks, playlists = playlists, albums = albums)
}

suspend fun LocalPluginEngine.searchSongs(keyword: String, sourceId: String = "aggregate"): List<SongModel> {
    val kw = keyword.trim()
    if (kw.isEmpty()) return emptyList()
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val buckets = mutableListOf<List<SongModel>>()
    for ((rec, host) in targets) {
        if (!host.hasCapability(rec.sourceId, "search@1")) continue
        val res = runCatching {
            host.invoke(
                rec.sourceId,
                "search@1",
                "searchSongs",
                JSONArray().put(kw).put(20).put(0),
            ) as? JSONObject
        }.getOrNull() ?: runCatching {
            val query = JSONObject().put("keyword", kw).put("type", "songs").put("limit", 20).put("offset", 0)
            host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
        }.getOrNull() ?: continue
        val arr = res.optJSONArray("items") ?: res.optJSONArray("songs") ?: continue
        val list = buildList {
            for (i in 0 until arr.length()) {
                arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
            }
        }
        if (list.isNotEmpty()) buckets.add(list)
    }
    return interleaveBuckets(buckets)
}

suspend fun LocalPluginEngine.resolveAudio(song: SongModel, quality: String = "lossless"): ResolvedAudioModel? {
    val normQ = MusicFormatters.normalizeQuality(quality)
    var primaryResult: ResolvedAudioModel? = null
    val primaryPair = findHostForSource(song.sourceId)
    if (primaryPair != null) {
        val (rec, host) = primaryPair
        if (host.hasCapability(rec.sourceId, "playback.audio@1")) {
            primaryResult = invokeResolveAudio(host, rec.sourceId, song, normQ)
        }
    }
    if (primaryResult != null && !primaryResult.isTrial) return primaryResult

    // 主源返回 30s 试听或失败时，自动跨已下载的其他插件匹配完整音源
    for ((rec, host) in enabledHosts()) {
        if (rec.sourceId.equals(song.sourceId, true)) continue
        if (!host.hasCapability(rec.sourceId, "search@1") || !host.hasCapability(rec.sourceId, "playback.audio@1")) continue
        val candidates = searchSongs("${song.title} ${song.artistText.substringBefore('/').trim()}", rec.sourceId)
        val best = candidates.firstOrNull { cand ->
            cand.title.contains(song.title, true) || song.title.contains(cand.title, true)
        } ?: candidates.firstOrNull() ?: continue
        val matched = invokeResolveAudio(host, rec.sourceId, best, normQ)
        if (matched != null && !matched.isTrial) return matched
    }
    return primaryResult
}

private suspend fun invokeResolveAudio(
    host: QuickJsPluginHost,
    sourceId: String,
    song: SongModel,
    quality: String,
): ResolvedAudioModel? {
    val songObj = songToPluginJson(song)
    val order = listOf("standard", "higher", "exhigh", "lossless", "hires", "jymaster")
    val startIdx = order.indexOf(quality).takeIf { it >= 0 } ?: 3
    val tiers = buildList {
        add(quality)
        for (i in (startIdx - 1) downTo 0) {
            if (order[i] != quality) add(order[i])
        }
    }
    var res: JSONObject? = null
    for (tier in tiers) {
        val cand = runCatching {
            host.invoke(sourceId, "playback.audio@1", "getAudioSource", JSONArray().put(songObj).put(tier)) as? JSONObject
        }.getOrNull() ?: runCatching {
            host.invoke(
                sourceId,
                "playback.audio@1",
                "resolve",
                JSONArray().put(songObj).put(JSONObject().put("quality", tier)),
            ) as? JSONObject
        }.getOrNull()
        if (cand != null && cand.optString("url").trim().isNotEmpty()) {
            res = cand
            break
        }
    }
    if (res == null) return null
    val url = res.optString("url").trim()
    if (url.isEmpty()) return null
    val isTrial = res.optBoolean("isTrial", false)
    val q = res.optString("quality", quality)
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
    return ResolvedAudioModel(url = url, qualityLabel = label, headers = headers, isTrial = isTrial)
}

suspend fun LocalPluginEngine.resolveLyrics(song: SongModel): Triple<String?, String?, String?> {
    val pair = findHostForSource(song.sourceId)
    if (pair != null) {
        val (rec, host) = pair
        if (host.hasCapability(rec.sourceId, "lyrics@1")) {
            val res = runCatching {
                host.invoke(rec.sourceId, "lyrics@1", "getLyrics", JSONArray().put(songToPluginJson(song))) as? JSONObject
            }.getOrNull()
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
    val resp = DirectHttp.get("https://lrclib.net/api/get?track_name=$qTitle&artist_name=$qArtist")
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
            val parsed = invokeComments(host, rec.sourceId, song, normSort)
            if (parsed.first.isNotEmpty() || parsed.second > 0L) return parsed
        }
    }
    for ((rec, host) in enabledHosts()) {
        if (rec.sourceId.equals(song.sourceId, true)) continue
        val hasCmt = host.hasCapability(rec.sourceId, "coda.comments@1") || host.hasCapability(rec.sourceId, "comments@1")
        if (!hasCmt || !host.hasCapability(rec.sourceId, "search@1")) continue
        val cand = searchSongs("${song.title} ${song.artistText.substringBefore('/').trim()}", rec.sourceId).firstOrNull() ?: continue
        val parsed = invokeComments(host, rec.sourceId, cand, normSort)
        if (parsed.first.isNotEmpty()) return parsed
    }
    return emptyList<CommentItemModel>() to 0L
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

suspend fun LocalPluginEngine.fetchPlaylistDetail(sourceId: String, playlistId: String): List<SongModel> {
    val (rec, host) = findHostForSource(sourceId) ?: return emptyList()
    if (!host.hasCapability(rec.sourceId, "catalog@1")) return emptyList()
    val res = runCatching {
        val entity = JSONObject().put("id", playlistId).put("sourceId", rec.sourceId)
        host.invoke(rec.sourceId, "catalog@1", "getPlaylistDetail", JSONArray().put(entity)) as? JSONObject
    }.getOrNull() ?: return emptyList()
    val arr = res.optJSONArray("tracks") ?: res.optJSONArray("songs") ?: return emptyList()
    return buildList {
        for (i in 0 until arr.length()) {
            arr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
        }
    }
}

suspend fun LocalPluginEngine.fetchAlbumDetail(
    sourceId: String,
    albumId: String,
    name: String = "",
    artist: String = "",
): AlbumDetailModel? {
    val pair = findHostForSource(sourceId)
    if (pair != null && pair.second.hasCapability(pair.first.sourceId, "catalog@1")) {
        val res = runCatching {
            val entity = JSONObject().put("id", albumId).put("sourceId", pair.first.sourceId).put("name", name).put("artist", artist)
            pair.second.invoke(pair.first.sourceId, "catalog@1", "getAlbumDetail", JSONArray().put(entity)) as? JSONObject
        }.getOrNull()
        if (res != null) return parseAlbumDetailJson(res, pair.first.sourceId, albumId, name, artist)
    }
    for ((rec, host) in enabledHosts()) {
        if (rec.sourceId.equals(sourceId, true) || !host.hasCapability(rec.sourceId, "catalog@1")) continue
        val res = runCatching {
            val entity = JSONObject().put("id", "").put("sourceId", rec.sourceId).put("name", name).put("artist", artist)
            host.invoke(rec.sourceId, "catalog@1", "getAlbumDetail", JSONArray().put(entity)) as? JSONObject
        }.getOrNull()
        if (res != null) return parseAlbumDetailJson(res, rec.sourceId, albumId, name, artist)
    }
    return null
}

suspend fun LocalPluginEngine.fetchArtistDetail(sourceId: String, artistId: String, name: String): ArtistDetailModel? {
    val pair = findHostForSource(sourceId)
    if (pair != null && pair.second.hasCapability(pair.first.sourceId, "catalog@1")) {
        val res = runCatching {
            val entity = JSONObject().put("id", artistId).put("sourceId", pair.first.sourceId).put("name", name)
            pair.second.invoke(pair.first.sourceId, "catalog@1", "getArtistDetail", JSONArray().put(entity)) as? JSONObject
        }.getOrNull()
        if (res != null) return parseArtistDetailJson(res, pair.first.sourceId, artistId, name)
    }
    for ((rec, host) in enabledHosts()) {
        if (rec.sourceId.equals(sourceId, true) || !host.hasCapability(rec.sourceId, "catalog@1")) continue
        val res = runCatching {
            val entity = JSONObject().put("id", "").put("sourceId", rec.sourceId).put("name", name)
            host.invoke(rec.sourceId, "catalog@1", "getArtistDetail", JSONArray().put(entity)) as? JSONObject
        }.getOrNull()
        if (res != null) return parseArtistDetailJson(res, rec.sourceId, artistId, name)
    }
    return null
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

internal fun songToPluginJson(song: SongModel): JSONObject = JSONObject()
    .put("id", song.id)
    .put("sourceId", song.sourceId)
    .put("title", song.title)
    .put("artists", song.artistText)
    .put("albumName", song.albumName)
    .put("durationMs", song.durationMs)
    .put("coverUrl", song.coverUrl ?: "")
    .apply {
        if (!song.extraJson.isNullOrBlank()) {
            runCatching { put("data", JSONObject(song.extraJson)) }
        }
    }

internal fun parsePluginSong(s: JSONObject, fallbackSource: String): SongModel {
    val artistsRaw = s.opt("artists")
    val artistText = when (artistsRaw) {
        is String -> artistsRaw.ifBlank { "未知歌手" }
        is JSONArray -> buildList {
            for (i in 0 until artistsRaw.length()) {
                val n = artistsRaw.optJSONObject(i)?.optString("name") ?: artistsRaw.optString(i)
                if (n.isNotBlank()) add(n)
            }
        }.joinToString(" / ").ifBlank { "未知歌手" }
        else -> "未知歌手"
    }
    val albumObj = s.optJSONObject("album")
    val albumName = albumObj?.optString("name")?.ifBlank { null }
        ?: s.optString("albumName").ifBlank { null }
        ?: (s.opt("album") as? String)?.ifBlank { null }
        ?: ""
    val dataObj = s.optJSONObject("data")
    return SongModel(
        id = s.optString("id"),
        sourceId = s.optString("sourceId", fallbackSource).ifBlank { fallbackSource },
        title = s.optString("title"),
        artistText = artistText,
        albumName = albumName,
        durationMs = s.optLong("durationMs", 0L),
        coverUrl = DirectHttp.normalizeHttpsUrl(s.optString("coverUrl").ifBlank { null }),
        artistId = s.optString("artistId", ""),
        albumId = s.optString("albumId", albumObj?.optString("id", "").orEmpty()),
        extraJson = dataObj?.toString(),
        coverReferer = s.optString("coverReferer").ifBlank { null },
    )
}

private fun parsePluginPlaylist(p: JSONObject?, rec: InstalledLocalPlugin): PlaylistItemModel? {
    if (p == null) return null
    val id = p.optString("id").trim()
    val name = p.optString("name").ifBlank { p.optString("title") }.trim()
    if (id.isEmpty() || name.isEmpty()) return null
    val sub = p.optBoolean("isSubscribed", p.optBoolean("subscribed", false))
    return PlaylistItemModel(
        id = id,
        sourceId = p.optString("sourceId", rec.sourceId).ifBlank { rec.sourceId },
        sourceName = p.optString("sourceName", rec.name).ifBlank { rec.name },
        shortName = rec.shortName,
        sourceOrder = rec.order,
        name = name,
        coverUrl = DirectHttp.normalizeHttpsUrl(p.optString("coverUrl").ifBlank { null }),
        copywriter = p.optString("copywriter", ""),
        trackCount = p.optInt("trackCount", 0),
        isPersonalized = p.optBoolean("isPersonalized", false),
        isCloud = true,
        groupName = p.optString("groupName").ifBlank { if (sub) "收藏的歌单" else "创建的歌单" },
        isSubscribed = sub,
    )
}

private fun parsePluginAlbum(a: JSONObject?, fallbackSource: String): AlbumItemModel? {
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

private fun parseAlbumDetailJson(
    detail: JSONObject,
    sourceId: String,
    albumId: String,
    fallbackName: String,
    fallbackArtist: String,
): AlbumDetailModel {
    val cover = DirectHttp.normalizeHttpsUrl(detail.optString("coverUrl").ifBlank { detail.optString("cover") })
    val arr = detail.optJSONArray("songs") ?: detail.optJSONArray("tracks")
    val tracks = buildList {
        if (arr != null) {
            for (i in 0 until arr.length()) {
                val s = parsePluginSong(arr.getJSONObject(i), sourceId)
                add(if (s.coverUrl.isNullOrBlank()) s.copy(coverUrl = cover) else s)
            }
        }
    }
    return AlbumDetailModel(
        id = detail.optString("id").ifBlank { albumId },
        sourceId = sourceId,
        name = detail.optString("name").ifBlank { fallbackName },
        artistName = detail.optString("artistName").ifBlank { fallbackArtist.ifBlank { "未知歌手" } },
        artistId = detail.optString("artistId", ""),
        coverUrl = cover,
        publishDate = detail.optString("publishDate", ""),
        company = detail.optString("company", ""),
        description = detail.optString("description", ""),
        tracks = tracks,
    )
}

private fun parseArtistDetailJson(
    detail: JSONObject,
    sourceId: String,
    artistId: String,
    fallbackName: String,
): ArtistDetailModel {
    val songsArr = detail.optJSONArray("hotSongs") ?: detail.optJSONArray("songs")
    val hotSongs = buildList {
        if (songsArr != null) {
            for (i in 0 until songsArr.length()) add(parsePluginSong(songsArr.getJSONObject(i), sourceId))
        }
    }
    val albumsArr = detail.optJSONArray("albums")
    val albums = buildList {
        if (albumsArr != null) {
            for (i in 0 until albumsArr.length()) parsePluginAlbum(albumsArr.optJSONObject(i), sourceId)?.let { add(it) }
        }
    }
    return ArtistDetailModel(
        id = detail.optString("id").ifBlank { artistId },
        sourceId = sourceId,
        name = detail.optString("name").ifBlank { fallbackName },
        avatarUrl = DirectHttp.normalizeHttpsUrl(detail.optString("avatarUrl").ifBlank { detail.optString("coverUrl") }),
        briefDesc = detail.optString("briefDesc", ""),
        musicSize = detail.optInt("musicSize", hotSongs.size),
        albumSize = detail.optInt("albumSize", albums.size),
        hotSongs = hotSongs,
        albums = albums,
    )
}

private fun <T> interleaveBuckets(buckets: List<List<T>>): List<T> {
    if (buckets.isEmpty()) return emptyList()
    val maxLen = buckets.maxOf { it.size }
    val out = ArrayList<T>()
    for (i in 0 until maxLen) {
        for (b in buckets) {
            if (i < b.size) out.add(b[i])
        }
    }
    return out
}
