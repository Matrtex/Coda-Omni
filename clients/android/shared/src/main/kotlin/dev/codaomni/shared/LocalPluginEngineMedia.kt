// Android 端本地纯插件引擎媒体编排扩展：推荐聚合洗牌、热搜、搜歌、歌词/评论/详情与资料库解析。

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

suspend fun LocalPluginEngine.resolveLyrics(song: SongModel): Triple<String?, String?, String?> =
    loadLyricPayload(song).let { Triple(it.main, it.translation, it.romanization) }

internal suspend fun LocalPluginEngine.loadLyricPayload(song: SongModel): LyricPayload {
    val pair = findHostForSource(song.sourceId)
    var failed = false
    if (pair != null) {
        val (rec, host) = pair
        if (host.hasCapability(rec.sourceId, "lyrics@1")) {
            val res = runCatching {
                host.invoke(rec.sourceId, "lyrics@1", "getLyrics", JSONArray().put(songToPluginJson(song)))
            }.onFailure { failed = true }.getOrNull()
            currentCoroutineContext().ensureActive()
            val payload = LyricPayload.extract(res)
            if (payload.instrumental || !payload.main.isNullOrBlank()) return payload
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
    if (resp?.code == 404 && !failed) return LyricPayload()
    check(resp != null && resp.code in 200..299) { "歌词请求失败" }
    return LyricPayload.extract(checkNotNull(resp.jsonOrNull()))
}

suspend fun LocalPluginEngine.fetchCommentsWithTotal(song: SongModel, sort: String = "hot"): Pair<List<CommentItemModel>, Long> =
    commentPage(song, CommentQuery(sort, 0, false), true, null).let { it.items to (it.total ?: it.items.size.toLong()) }

suspend fun LocalPluginEngine.fetchSourceLibrary(sourceId: String): Pair<List<PlaylistItemModel>, List<SongModel>> {
    val loaded = fetchAccountLibrary(sourceId)
    return loaded?.playlists.orEmpty() to loaded?.likedSongs.orEmpty()
}

suspend fun LocalPluginEngine.fetchPlaylistDetail(
    sourceId: String,
    playlistId: String,
    name: String = "",
): List<SongModel> {
    if (playlistId.isBlank()) return emptyList()
    val (rec, host) = findHostForSource(sourceId) ?: return emptyList()
    val entity = JSONObject().put("id", playlistId).put("sourceId", rec.sourceId).put("name", name)
    val res = when {
        host.hasCapability(rec.sourceId, "catalog@1") -> runCatching {
            pagedDetail(host, entity, "playlist")
                ?: host.invoke(rec.sourceId, "catalog@1", "getPlaylistDetail", JSONArray().put(entity)) as? JSONObject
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
    return emptyList()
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
