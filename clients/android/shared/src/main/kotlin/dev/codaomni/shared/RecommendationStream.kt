// 按来源发布首页推荐，空数组表示成功，缺失、超时和解析失败由上层保留旧数据。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

data class RecommendationShelf(val sourceId: String, val bundle: RecommendBundleModel?)

fun mergeRecommendations(shelves: List<RecommendBundleModel>): RecommendBundleModel {
    val personal = shelves.flatMap { it.playlists }.filter { it.isPersonalized }
    val public = interleaveBuckets(shelves.map { it.playlists.filterNot { p -> p.isPersonalized } })
    return RecommendBundleModel(
        interleaveBuckets(shelves.map { it.tracks }).distinctBy { it.songKey }.take(48),
        (personal + public).distinctBy { it.playlistKey }.take(30),
        interleaveBuckets(shelves.map { it.albums }).distinctBy { it.albumKey }.take(24),
    )
}

internal fun parseRecommendation(
    data: JSONObject,
    id: String,
    playlist: (JSONObject) -> PlaylistItemModel?,
): RecommendBundleModel? {
    if (data.optBoolean("failed") || data.optBoolean("ok", true).not() || data.optCleanString("error").isNotBlank()) return null
    val songs = data.optJSONArray("tracks") ?: data.optJSONArray("songs")
    val lists = data.optJSONArray("playlists")
    val albums = data.optJSONArray("albums")
    if (songs == null && lists == null && albums == null) return null
    fun JSONArray?.rows() = (0 until (this?.length() ?: 0)).mapNotNull { this?.optJSONObject(it) }
        .filter { it.optCleanString("sourceId", id).equals(id, true) }
    val bundle = RecommendBundleModel(
        songs.rows().map { parsePluginSong(it, id) }.filter { it.id.isNotBlank() && it.title.isNotBlank() },
        lists.rows().mapNotNull(playlist),
        albums.rows().mapNotNull { parsePluginAlbum(it, id) },
    )
    val hasRows = listOfNotNull(songs, lists, albums).any { it.length() > 0 }
    return bundle.takeUnless { hasRows && it == RecommendBundleModel() }
}

private suspend fun LocalPluginEngine.loadShelf(id: String): RecommendBundleModel? = withTimeoutOrNull(10_000L) {
    val (rec, host) = findHostForSource(id) ?: return@withTimeoutOrNull null
    val (capability, method) = when {
        host.hasCapability(id, "recommendations@1") -> "recommendations@1" to "getRecommendations"
        host.hasCapability(id, "explore@1") -> "explore@1" to "getRecommend"
        host.hasCapability(id, "recommend@1") -> "recommend@1" to "getHome"
        else -> return@withTimeoutOrNull RecommendBundleModel()
    }
    val data = host.invoke(id, capability, method, JSONArray()) as? JSONObject ?: return@withTimeoutOrNull null
    parseRecommendation(data, id) { parsePluginPlaylist(it, rec) }?.let {
        it.copy(tracks = it.tracks.shuffled(), playlists = it.playlists.shuffled(), albums = it.albums.shuffled())
    }
}

private suspend fun loadSafely(load: suspend () -> RecommendBundleModel?): RecommendBundleModel? = try {
    load()
} catch (e: CancellationException) {
    throw e
} catch (_: Exception) {
    null
}

private fun LocalPluginEngine.localShelves(ids: List<String>) = channelFlow {
    ids.forEach { id ->
        launch { send(RecommendationShelf(id, loadSafely { loadShelf(id) })) }
    }
}.flowOn(Dispatchers.IO)

suspend fun LocalPluginEngine.fetchRecommendBundle(pluginId: String? = null): RecommendBundleModel {
    val ids = listInstalledPlugins().filter {
        it.enabled && (pluginId.isNullOrBlank() || pluginId.equals("aggregate", true) ||
            it.sourceId.equals(pluginId, true) || it.id.equals(pluginId, true))
    }.map { it.sourceId }
    val shelves = localShelves(ids).toList().associate { it.sourceId to it.bundle }
    return mergeRecommendations(ids.mapNotNull { shelves[it] })
}

fun BridgeApiClient.recommendations(ids: List<String>): Flow<RecommendationShelf> {
    if (!remoteBridgeOnline) return pluginEngine.localShelves(ids)
    val endpoint = baseUrl
    fun query(id: String) = "?pluginId=" + URLEncoder.encode(id, "UTF-8")
    return channelFlow {
        if (ids.isEmpty()) return@channelFlow
        val suffix = ids.singleOrNull()?.let(::query).orEmpty()
        val streamed = readStream("/api/recommend/stream$suffix") { data ->
            val id = data.optCleanString("sourceId")
            if (id in ids) send(RecommendationShelf(id, parseRecommendation(data, id) { parsePlaylistObject(it, id) }))
        }
        if (!streamed) {
            ids.forEach { id ->
                launch {
                    val bundle = loadSafely {
                        val data = request("GET", "/api/recommend" + query(id), expectedBaseUrl = endpoint)
                        parseRecommendation(data, id) { parsePlaylistObject(it, id) }
                    }
                    send(RecommendationShelf(id, bundle))
                }
            }
        }
    }.flowOn(Dispatchers.IO)
}
