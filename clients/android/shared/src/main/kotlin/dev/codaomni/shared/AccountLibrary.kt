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
    val restricted: Boolean = false,
)

internal fun parseAccountLibrary(
    root: JSONObject,
    sourceId: String,
    parsePlaylist: (JSONObject) -> PlaylistItemModel?,
): AccountLibrary? {
    if (root.optBoolean("restricted") || root.optString("status") in listOf("forbidden", "unauthorized") ||
        root.optString("code") in listOf("401", "403", "permission_denied", "login_required")) {
        return AccountLibrary(null, null, restricted = true)
    }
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
    var denied = false
    suspend fun invoke(method: String): Any? = try {
        host.invoke(rec.sourceId, "library@1", method, JSONArray())
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        if (e.message?.contains(Regex("权限|未登录|forbidden|unauthorized|permission_denied|\\b40[13]\\b", RegexOption.IGNORE_CASE)) == true) denied = true
        null
    }

    val full = invoke("getUserLibrary") as? JSONObject
    val result = full ?: JSONObject()
        .put("playlists", invoke("getUserPlaylists"))
        .put("likedSongs", invoke("getLikedSongs"))
    if (denied) return AccountLibrary(null, null, restricted = true)
    return parseAccountLibrary(result, rec.sourceId) { parsePluginPlaylist(it, rec) }
}

suspend fun BridgeApiClient.fetchAccountLibrary(sourceId: String): AccountLibrary? = withContext(Dispatchers.IO) {
    try {
        if (remoteBridgeOnline) {
            val encoded = URLEncoder.encode(sourceId, "UTF-8")
            val (status, data) = requestRaw("GET", "/api/sources/$encoded/library", expectedBaseUrl = baseUrl)
            if (status == 401 || status == 403) return@withContext AccountLibrary(null, null, restricted = true)
            if (status !in 200..299) return@withContext null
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
