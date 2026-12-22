// Android 端跨平台多维度聚合搜索扩展：同时支持插件沙盒与远程 Bridge 并发检索歌手与专辑（供新发现与搜索页使用）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

suspend fun LocalPluginEngine.searchArtists(
    keyword: String,
    sourceId: String = "aggregate",
    limit: Int = 14,
): List<ArtistItemModel> {
    val kw = keyword.trim()
    if (kw.isEmpty()) return emptyList()
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val seen = HashSet<String>()
    val buckets = mutableListOf<List<ArtistItemModel>>()
    for ((rec, host) in targets) {
        if (!host.hasCapability(rec.sourceId, "search@1")) continue
        val res = runCatching {
            host.invoke(
                rec.sourceId,
                "search@1",
                "searchArtists",
                JSONArray().put(kw).put(limit).put(0),
            ) as? JSONObject
        }.getOrNull() ?: runCatching {
            val query = JSONObject().put("keyword", kw).put("type", "artists").put("limit", limit).put("offset", 0)
            host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
        }.getOrNull() ?: continue
        val arr = res.optJSONArray("items") ?: res.optJSONArray("artists") ?: continue
        val list = buildList {
            for (i in 0 until arr.length()) {
                val parsed = parseArtistSummaryJson(arr.optJSONObject(i), rec.sourceId, rec.name) ?: continue
                if (seen.add("${parsed.sourceId}:${parsed.id}:${parsed.name.lowercase()}")) add(parsed)
            }
        }
        if (list.isNotEmpty()) buckets.add(list)
    }
    return interleaveSearchBuckets(buckets).take(28)
}

suspend fun LocalPluginEngine.searchAlbums(
    keyword: String,
    sourceId: String = "aggregate",
    limit: Int = 16,
): List<AlbumItemModel> {
    val kw = keyword.trim()
    if (kw.isEmpty()) return emptyList()
    val hosts = enabledHosts()
    val targets = if (sourceId.isBlank() || sourceId.equals("aggregate", true)) {
        hosts
    } else {
        hosts.filter { it.first.sourceId.equals(sourceId, true) }
    }
    val seen = HashSet<String>()
    val buckets = mutableListOf<List<AlbumItemModel>>()
    for ((rec, host) in targets) {
        if (!host.hasCapability(rec.sourceId, "search@1")) continue
        val res = runCatching {
            host.invoke(
                rec.sourceId,
                "search@1",
                "searchAlbums",
                JSONArray().put(kw).put(limit).put(0),
            ) as? JSONObject
        }.getOrNull() ?: runCatching {
            val query = JSONObject().put("keyword", kw).put("type", "albums").put("limit", limit).put("offset", 0)
            host.invoke(rec.sourceId, "search@1", "search", JSONArray().put(query)) as? JSONObject
        }.getOrNull() ?: continue
        val arr = res.optJSONArray("items") ?: res.optJSONArray("albums") ?: continue
        val list = buildList {
            for (i in 0 until arr.length()) {
                val parsed = parseAlbumSummaryJson(arr.optJSONObject(i), rec.sourceId) ?: continue
                if (seen.add("${parsed.sourceId}:${parsed.id}")) add(parsed)
            }
        }
        if (list.isNotEmpty()) buckets.add(list)
    }
    return interleaveSearchBuckets(buckets).take(30)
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
