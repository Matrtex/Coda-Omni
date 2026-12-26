// Android 端跨平台多维度聚合搜索扩展：同时支持插件沙盒与远程 Bridge 并发检索歌手与专辑（供新发现与搜索页使用）。

package dev.codaomni.shared

import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

data class SearchBundleResult(
    val songs: List<SongModel> = emptyList(),
    val artists: List<ArtistItemModel> = emptyList(),
    val albums: List<AlbumItemModel> = emptyList(),
)

private data class CachedSourceSearch(
    val expiresAtMs: Long,
    val bundle: SearchBundleResult,
)

private val sourceSearchCache = ConcurrentHashMap<String, CachedSourceSearch>()
private const val SEARCH_CACHE_TTL_MS = 120_000L
private const val SEARCH_SOURCE_TIMEOUT_MS = 6_000L

/** 单沙盒三路并发 + 多平台流式回调聚合搜索：最快平台约 300ms 即可出首屏，无需苦等慢源。 */
suspend fun LocalPluginEngine.searchBundleStreaming(
    keyword: String,
    sourceId: String = "aggregate",
    onPartial: suspend (SearchBundleResult) -> Unit,
): SearchBundleResult = coroutineScope {
    val kw = keyword.trim()
    if (kw.isEmpty()) return@coroutineScope SearchBundleResult()
    val targets = listInstalledPlugins().filter {
        it.enabled && (sourceId.isBlank() || sourceId.equals("aggregate", true) || it.sourceId.equals(sourceId, true))
    }
    val order = targets.associate { it.sourceId.lowercase() to it.order }
    val mergeLock = Mutex()
    var snapshot = SearchBundleResult()
    val jobs = targets.map { rec ->
        async(Dispatchers.IO) {
            val cacheKey = "${rec.sha256}:${rec.sourceId.lowercase()}:${kw.lowercase()}"
            val now = System.currentTimeMillis()
            val cached = sourceSearchCache[cacheKey]?.takeIf { it.expiresAtMs > now }?.bundle
            val bundle = cached ?: withTimeoutOrNull(SEARCH_SOURCE_TIMEOUT_MS) {
                val res = runCatching {
                    val host = findHostForSource(rec.sourceId)?.second ?: return@withTimeoutOrNull null
                    if (!host.hasCapability(rec.sourceId, "search@1")) return@withTimeoutOrNull null
                    host.invoke(
                        rec.sourceId,
                        "search@1",
                        "__bundle",
                        JSONArray().put(kw).put(20).put(14).put(16).put(0),
                    ) as? JSONObject
                }.getOrNull() ?: return@withTimeoutOrNull null
                val sArr = res.optJSONObject("songs")?.let { it.optJSONArray("items") ?: it.optJSONArray("songs") }
                val arArr = res.optJSONObject("artists")?.let { it.optJSONArray("items") ?: it.optJSONArray("artists") }
                val alArr = res.optJSONObject("albums")?.let { it.optJSONArray("items") ?: it.optJSONArray("albums") }
                val songs = buildList {
                    if (sArr != null) for (i in 0 until sArr.length()) sArr.optJSONObject(i)?.let { add(parsePluginSong(it, rec.sourceId)) }
                }
                val artists = buildList {
                    if (arArr != null) for (i in 0 until arArr.length()) parseArtistSummaryJson(arArr.optJSONObject(i), rec.sourceId, rec.name)?.let { add(it) }
                }
                val albums = buildList {
                    if (alArr != null) for (i in 0 until alArr.length()) parseAlbumSummaryJson(alArr.optJSONObject(i), rec.sourceId)?.let { add(it) }
                }
                SearchBundleResult(songs, artists, albums).onlySource(rec.sourceId).also { b ->
                    if (b.songs.isNotEmpty() || b.artists.isNotEmpty() || b.albums.isNotEmpty()) {
                        sourceSearchCache[cacheKey] = CachedSourceSearch(now + SEARCH_CACHE_TTL_MS, b)
                    }
                }
            } ?: return@async

            if (bundle.songs.isEmpty() && bundle.artists.isEmpty() && bundle.albums.isEmpty()) return@async
            mergeLock.withLock {
                currentCoroutineContext().ensureActive()
                snapshot = (snapshot + bundle).ranked(kw, sourceId, order)
                onPartial(snapshot)
            }
        }
    }
    jobs.awaitAll()
    snapshot
}

private fun JSONObject.searchBatch(id: String): SearchBundleResult {
    fun items(name: String): List<JSONObject> {
        val data = optJSONArray(name) ?: return emptyList()
        return (0 until data.length()).mapNotNull { data.optJSONObject(it) }
    }
    return SearchBundleResult(
        items("songs").map { parsePluginSong(it, id) },
        items("artists").mapNotNull { parseArtistSummaryJson(it, id, optString("sourceName")) },
        items("albums").mapNotNull { parseAlbumSummaryJson(it, id) },
    ).onlySource(id)
}

suspend fun BridgeApiClient.aggregateSearchBundleStreaming(
    keyword: String,
    sourceId: String = "aggregate",
    onPartial: suspend (SearchBundleResult) -> Unit,
): SearchBundleResult = withContext(Dispatchers.IO) {
    if (keyword.isBlank() || sourceId == "library") return@withContext SearchBundleResult()
    if (!remoteBridgeOnline) return@withContext pluginEngine.searchBundleStreaming(keyword, sourceId, onPartial)
    val body = JSONObject().put("keyword", keyword.trim()).put("songLimit", 20).put("artistLimit", 14).put("albumLimit", 16)
    val aggregate = sourceId.isBlank() || sourceId.equals("aggregate", true)
    if (!aggregate) body.put("sourceIds", JSONArray().put(sourceId))
    val order = mutableMapOf<String, Int>()
    var snapshot = SearchBundleResult()
    val lock = Mutex()
    suspend fun publish(batch: SearchBundleResult) = lock.withLock {
        currentCoroutineContext().ensureActive()
        val next = (snapshot + batch).ranked(keyword, sourceId, order)
        if (next != snapshot) {
            snapshot = next
            onPartial(next)
        }
    }
    val streamed = try {
        readStream("/api/aggregate/search/stream", body) { line ->
            val id = line.optCleanString("sourceId")
            if (id.isNotBlank() && (aggregate || id.equals(sourceId, true))) {
                order[id.lowercase()] = line.optInt("order", 100)
                publish(line.searchBatch(id))
            }
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: java.io.IOException) {
        // 断流保留已经显示的来源，避免重发全部请求。
        true
    } catch (_: IllegalStateException) {
        true
    }
    if (!streamed) {
        val ids = if (aggregate) {
            fetchAuthSummary().filter { it.enabled }.onEach { order[it.sourceId.lowercase()] = it.order }
                .map { it.sourceId }.ifEmpty { listOf(sourceId) }
        } else listOf(sourceId)
        coroutineScope {
            ids.forEach { id ->
                async { publish(SearchBundleResult(songs = aggregateSearchSongs(keyword, id))) }
                async { publish(SearchBundleResult(artists = aggregateSearchArtists(keyword, id))) }
                async { publish(SearchBundleResult(albums = aggregateSearchAlbums(keyword, id))) }
            }
        }
    }
    snapshot
}

suspend fun LocalPluginEngine.searchArtists(
    keyword: String,
    sourceId: String = "aggregate",
    limit: Int = 14,
): List<ArtistItemModel> = coroutineScope {
    val kw = keyword.trim()
    if (kw.isEmpty()) return@coroutineScope emptyList()
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val buckets = targets.map { (rec, host) ->
        async(Dispatchers.IO) {
            if (!host.hasCapability(rec.sourceId, "search@1")) return@async emptyList()
            withTimeoutOrNull(SEARCH_SOURCE_TIMEOUT_MS) {
                val res = runCatching {
                    host.invoke(rec.sourceId, "search@1", "searchArtists", JSONArray().put(kw).put(limit).put(0)) as? JSONObject
                }.getOrNull() ?: runCatching {
                    val query = JSONObject().put("keyword", kw).put("type", "artists").put("limit", limit).put("offset", 0)
                    host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
                }.getOrNull() ?: return@withTimeoutOrNull emptyList()
                val arr = res.optJSONArray("items") ?: res.optJSONArray("artists") ?: return@withTimeoutOrNull emptyList()
                buildList {
                    for (i in 0 until arr.length()) parseArtistSummaryJson(arr.optJSONObject(i), rec.sourceId, rec.name)?.let { add(it) }
                }
            }.orEmpty()
        }
    }.awaitAll().filter { it.isNotEmpty() }
    val seen = HashSet<String>()
    interleaveSearchBuckets(buckets).filter { seen.add("${it.sourceId}:${it.id}:${it.name.lowercase()}") }.take(28)
}

suspend fun LocalPluginEngine.searchAlbums(
    keyword: String,
    sourceId: String = "aggregate",
    limit: Int = 16,
): List<AlbumItemModel> = coroutineScope {
    val kw = keyword.trim()
    if (kw.isEmpty()) return@coroutineScope emptyList()
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val buckets = targets.map { (rec, host) ->
        async(Dispatchers.IO) {
            if (!host.hasCapability(rec.sourceId, "search@1")) return@async emptyList()
            withTimeoutOrNull(SEARCH_SOURCE_TIMEOUT_MS) {
                val res = runCatching {
                    host.invoke(rec.sourceId, "search@1", "searchAlbums", JSONArray().put(kw).put(limit).put(0)) as? JSONObject
                }.getOrNull() ?: runCatching {
                    val query = JSONObject().put("keyword", kw).put("type", "albums").put("limit", limit).put("offset", 0)
                    host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
                }.getOrNull() ?: return@withTimeoutOrNull emptyList()
                val arr = res.optJSONArray("items") ?: res.optJSONArray("albums") ?: return@withTimeoutOrNull emptyList()
                buildList {
                    for (i in 0 until arr.length()) parseAlbumSummaryJson(arr.optJSONObject(i), rec.sourceId)?.let { add(it) }
                }
            }.orEmpty()
        }
    }.awaitAll().filter { it.isNotEmpty() }
    val seen = HashSet<String>()
    interleaveSearchBuckets(buckets).filter { seen.add("${it.sourceId}:${it.id}") }.take(30)
}

suspend fun BridgeApiClient.aggregateSearchArtists(
    keyword: String,
    sourceId: String = "aggregate",
): List<ArtistItemModel> = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val body = JSONObject()
                .put("keyword", keyword)
                .put("type", "artists")
                .put("limit", 14)
                .put("offset", 0)
            if (sourceId.isNotBlank() && !sourceId.equals("aggregate", true)) {
                body.put("sourceIds", JSONArray().put(sourceId))
            }
            val root = request("POST", "/api/aggregate/search", body.toString())
            val buckets = root.optJSONArray("results") ?: return@runCatching emptyList()
            val seen = HashSet<String>()
            buildList {
                for (b in 0 until buckets.length()) {
                    val bucket = buckets.getJSONObject(b)
                    val sid = bucket.optString("sourceId", "plugin")
                    val sname = bucket.optString("sourceName", "")
                    val items = bucket.optJSONArray("items") ?: continue
                    for (i in 0 until items.length()) {
                        val parsed = parseArtistSummaryJson(items.optJSONObject(i), sid, sname) ?: continue
                        if (seen.add("${parsed.sourceId}:${parsed.id}:${parsed.name.lowercase()}")) add(parsed)
                    }
                }
            }
        }.getOrDefault(emptyList())
    }
    pluginEngine.searchArtists(keyword, sourceId)
}

suspend fun BridgeApiClient.aggregateSearchAlbums(
    keyword: String,
    sourceId: String = "aggregate",
): List<AlbumItemModel> = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val body = JSONObject()
                .put("keyword", keyword)
                .put("type", "albums")
                .put("limit", 16)
                .put("offset", 0)
            if (sourceId.isNotBlank() && !sourceId.equals("aggregate", true)) {
                body.put("sourceIds", JSONArray().put(sourceId))
            }
            val root = request("POST", "/api/aggregate/search", body.toString())
            val buckets = root.optJSONArray("results") ?: return@runCatching emptyList()
            val seen = HashSet<String>()
            buildList {
                for (b in 0 until buckets.length()) {
                    val bucket = buckets.getJSONObject(b)
                    val sid = bucket.optString("sourceId", "plugin")
                    val items = bucket.optJSONArray("items") ?: continue
                    for (i in 0 until items.length()) {
                        val parsed = parseAlbumSummaryJson(items.optJSONObject(i), sid) ?: continue
                        if (seen.add("${parsed.sourceId}:${parsed.id}")) add(parsed)
                    }
                }
            }
        }.getOrDefault(emptyList())
    }
    pluginEngine.searchAlbums(keyword, sourceId)
}

internal fun parseArtistSummaryJson(
    a: JSONObject?,
    fallbackSource: String,
    fallbackSourceName: String = "",
): ArtistItemModel? {
    if (a == null) return null
    val name = a.optString("name").trim()
    if (name.isEmpty()) return null
    val id = a.opt("id")?.toString()?.trim().orEmpty()
    val rawAvatar = a.optString("avatarUrl").ifBlank {
        a.optString("coverUrl").ifBlank { a.optString("picUrl") }
    }.ifBlank { null }
    return ArtistItemModel(
        id = id,
        sourceId = a.optString("sourceId", fallbackSource).ifBlank { fallbackSource },
        sourceName = a.optString("sourceName", fallbackSourceName).ifBlank { fallbackSourceName },
        name = name,
        avatarUrl = DirectHttp.normalizeHttpsUrl(rawAvatar),
        musicSize = a.optInt("musicSize", 0),
        albumSize = a.optInt("albumSize", 0),
    )
}

internal fun parseAlbumSummaryJson(a: JSONObject?, fallbackSource: String): AlbumItemModel? {
    if (a == null) return null
    val id = a.opt("id")?.toString()?.trim().orEmpty()
    val name = a.optString("name").ifBlank { a.optString("title") }.trim()
    if (id.isEmpty() || name.isEmpty()) return null
    var artistName = a.optString("artistName").trim()
    if (artistName.isEmpty()) {
        val rawAr = a.opt("artists")
        artistName = when (rawAr) {
            is String -> rawAr.trim()
            is JSONArray -> buildList {
                for (i in 0 until rawAr.length()) {
                    val n = rawAr.optJSONObject(i)?.optString("name") ?: rawAr.optString(i)
                    if (n.isNotBlank()) add(n)
                }
            }.joinToString(" / ")
            else -> a.optJSONObject("artist")?.optString("name").orEmpty().trim()
        }
    }
    return AlbumItemModel(
        id = id,
        sourceId = a.optString("sourceId", fallbackSource).ifBlank { fallbackSource },
        name = name,
        artistName = artistName.ifEmpty { "未知歌手" },
        coverUrl = DirectHttp.normalizeHttpsUrl(a.optString("coverUrl").ifBlank { a.optString("picUrl") }.ifBlank { null }),
        publishDate = a.optString("publishDate", ""),
        trackCount = a.optInt("trackCount", 0),
        artistId = a.optString("artistId", ""),
    )
}

private fun <T> interleaveSearchBuckets(buckets: List<List<T>>): List<T> {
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
