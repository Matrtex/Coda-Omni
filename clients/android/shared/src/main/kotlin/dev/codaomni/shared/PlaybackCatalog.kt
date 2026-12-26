// 将歌单、专辑和歌手分页合并为现有队列模型，保留插件原始歌曲对象与来源。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject

private enum class CatalogPage(val kind: String, val method: String, val field: String, vararg val aliases: String) {
    PLAYLIST("playlist", "getPlaylistTracksPage", "tracks", "songs"),
    ALBUM("album", "getAlbumTracksPage", "songs", "tracks"),
    SONGS("artist_songs", "getArtistSongs", "hotSongs", "songs", "tracks", "list"),
    ALBUMS("artist_albums", "getArtistAlbums", "albums"),
}

private suspend fun collectCatalog(
    entity: JSONObject,
    kind: String,
    cache: PlaybackCache,
    read: suspend (CatalogPage, Int, Int) -> JSONObject?,
): JSONObject? {
    val version = cache.generation.value
    val pages = when (kind) {
        "artist" -> listOf(CatalogPage.SONGS, CatalogPage.ALBUMS)
        "album" -> listOf(CatalogPage.ALBUM)
        else -> listOf(CatalogPage.PLAYLIST)
    }
    val source = entity.getString("sourceId")
    val detail = JSONObject(entity.toString())
    var found = false
    for (page in pages) {
        val rows = JSONArray()
        val seen = hashSetOf<String>()
        val limit = if (page == CatalogPage.ALBUMS) 30 else 50
        var offset = 0
        while (true) {
            currentCoroutineContext().ensureActive()
            val root = try {
                read(page, offset, limit)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            } ?: break
            cache.check(version)
            if (!root.optCleanString("sourceId", source).equals(source, true)) break
            val items = listOf("items", page.field, *page.aliases).firstNotNullOfOrNull(root::optJSONArray) ?: break
            if (offset == 0) {
                val meta = root.optJSONObject("meta") ?: root
                for (key in listOf("name", "artistName", "artistId", "coverUrl", "avatarUrl", "publishDate",
                    "company", "description", "briefDesc", "musicSize", "albumSize")) {
                    if (!meta.isNull(key)) detail.put(key, meta.opt(key))
                }
                if (!detail.has("briefDesc")) detail.put("briefDesc", meta.opt("bio"))
            }
            val before = rows.length()
            for (i in 0 until items.length()) {
                val row = items.optJSONObject(i) ?: continue
                val id = row.optCleanString("id")
                if (id.isNotEmpty() && seen.add(id)) rows.put(row.put("sourceId", source))
            }
            val next = root.optInt("nextOffset", offset + items.length())
            if (next <= offset || before == rows.length() || !root.optBoolean("hasMore", next < root.optInt("total"))) break
            offset = next
        }
        if (rows.length() > 0) {
            found = true
            detail.put(page.field, rows)
        }
    }
    cache.check(version)
    return detail.takeIf { found }
}

internal suspend fun LocalPluginEngine.pagedDetail(host: QuickJsPluginHost, entity: JSONObject, kind: String): JSONObject? =
    collectCatalog(entity, kind, playbackCache) { page, offset, limit ->
        val args = JSONArray().put(entity).put(offset).put(limit).put(false)
        when (val raw = host.invoke(entity.getString("sourceId"), "catalog@1", page.method, args)) {
            is JSONArray -> JSONObject().put("items", raw)
            is JSONObject -> raw
            else -> null
        }
    }

internal suspend fun BridgeApiClient.remoteDetail(entity: JSONObject): JSONObject? {
    val kind = entity.getString("kind")
    val cache = pluginEngine.playbackCache
    val version = cache.generation.value
    val paged = collectCatalog(entity, kind, cache) { page, offset, limit ->
        val body = JSONObject(entity.toString()).put("kind", page.kind).put("offset", offset).put("limit", limit)
        val (status, result) = requestMedia("/api/detail/page", body, acceptErrorBody = true)
        if (status == 409) cache.invalidate()
        result.takeIf { status in 200..299 }
    }
    if (paged != null) return paged
    val legacy = requestMedia("/api/detail", entity.put("allowCrossSourceFallback", false)).second.optJSONObject("detail")
    cache.check(version)
    return legacy?.takeIf { it.optCleanString("sourceId", entity.getString("sourceId")) == entity.getString("sourceId") }
}
