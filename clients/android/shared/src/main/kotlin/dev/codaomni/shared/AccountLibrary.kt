// 统一读取端上插件和远程账号的歌单与喜欢列表，区分缺失字段与有效空列表。

package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

data class AccountLibrary(
    val playlists: List<PlaylistItemModel>?,
    val likedSongs: List<SongModel>?,
)

internal fun parseAccountLibrary(
    root: JSONObject,
    sourceId: String,
    parsePlaylist: (JSONObject) -> PlaylistItemModel?,
): AccountLibrary? {
    fun rows(key: String): JSONArray? {
        val page = root.optJSONObject(key)
        return root.optJSONArray(key) ?: page?.optJSONArray("items")
            ?: page?.optJSONArray(if (key == "likedSongs") "songs" else key)
    }
    val playlists = rows("playlists")?.let { array ->
        (0 until array.length()).mapNotNull { index ->
            array.optJSONObject(index)?.let(parsePlaylist)?.copy(sourceId = sourceId)
        }.takeIf { it.isNotEmpty() || array.length() == 0 }
    }
    val liked = rows("likedSongs")?.let { array ->
        (0 until array.length()).mapNotNull { index ->
            val item = array.optJSONObject(index) ?: return@mapNotNull null
            parsePluginSong(item, sourceId).takeIf { it.id.isNotBlank() && it.title.isNotBlank() }
                ?.copy(sourceId = sourceId)
        }.takeIf { it.isNotEmpty() || array.length() == 0 }
    }
    if (playlists == null && liked == null) return null
    return AccountLibrary(playlists, liked)
}

internal suspend fun LocalPluginEngine.fetchAccountLibrary(sourceId: String): AccountLibrary? {
    val (rec, host) = findHostForSource(sourceId) ?: return null
    if (!host.hasCapability(rec.sourceId, "library@1")) return null
    suspend fun invoke(method: String): Any? = try {
        host.invoke(rec.sourceId, "library@1", method, JSONArray())
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }

    val full = invoke("getUserLibrary") as? JSONObject
    val result = full ?: JSONObject()
        .put("playlists", invoke("getUserPlaylists"))
        .put("likedSongs", invoke("getLikedSongs"))
    return parseAccountLibrary(result, rec.sourceId) { parsePluginPlaylist(it, rec) }
}

suspend fun BridgeApiClient.fetchAccountLibrary(sourceId: String): AccountLibrary? = withContext(Dispatchers.IO) {
    try {
        if (remoteBridgeOnline) {
            val encoded = URLEncoder.encode(sourceId, "UTF-8")
            val data = request("GET", "/api/sources/$encoded/library", expectedBaseUrl = baseUrl)
            parseAccountLibrary(data, sourceId) { parsePlaylistObject(it, sourceId) }
        } else {
            pluginEngine.fetchAccountLibrary(sourceId)
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }
}

// 首页优先请求歌单元数据，不把喜欢列表作为展示歌单的前置条件。
suspend fun BridgeApiClient.fetchPlaylistSummary(sourceId: String): List<PlaylistItemModel>? = withContext(Dispatchers.IO) {
    try {
        if (remoteBridgeOnline) {
            val encoded = URLEncoder.encode(sourceId, "UTF-8")
            val data = request("GET", "/api/sources/$encoded/library?summary=1", expectedBaseUrl = baseUrl)
            parseAccountLibrary(data, sourceId) { parsePlaylistObject(it, sourceId) }?.playlists
        } else {
            val (rec, host) = pluginEngine.findHostForSource(sourceId) ?: return@withContext null
            val rows = host.invoke(sourceId, "library@1", "getUserPlaylists", JSONArray())
            parseAccountLibrary(JSONObject().put("playlists", rows), sourceId) { parsePluginPlaylist(it, rec) }?.playlists
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }
}
