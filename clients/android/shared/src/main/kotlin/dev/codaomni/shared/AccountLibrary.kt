// 统一读取端上插件和远程账号的歌单与喜欢列表，区分缺失字段与有效空列表。

package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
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

internal suspend fun QuickJsPluginHost.supports(source: String, capability: String, method: String): Boolean =
    hasCapability(source, capability) && invoke(source, capability, "__hasMethod", JSONArray().put(method)) == true

private suspend fun <T> optional(block: suspend () -> T): T? = try {
    block()
} catch (e: CancellationException) {
    throw e
} catch (_: Exception) {
    null
}

// 同一轮只发布完整结果。短暂掉线时按原游标重试，不能把首批或重复页当成完整列表。
internal suspend fun collectLikes(
    sources: List<String>,
    page: suspend (Int) -> JSONObject,
): Map<String, List<SongModel>> {
    val result = linkedMapOf<String, SongModel>()
    val successful = sources.toMutableSet()
    var offset = 0
    var duplicates = 0
    while (true) {
        val data = try {
            page(offset)
        } catch (_: java.io.IOException) {
            page(offset)
        }
        val rows = data.optJSONArray("items") ?: data.optJSONArray("songs") ?: error("缺少喜欢列表")
        data.optJSONArray("failedSources")?.let { failed ->
            for (i in 0 until failed.length()) successful.remove(failed.optString(i))
        }
        data.optJSONArray("sources")?.let { ok -> successful.retainAll((0 until ok.length()).map { ok.getString(it) }.toSet()) }
        val before = result.size
        for (i in 0 until rows.length()) {
            val song = parsePluginSong(rows.getJSONObject(i), sources.singleOrNull().orEmpty())
            require(song.sourceId in sources && song.id.isNotBlank() && song.title.isNotBlank())
            result.putIfAbsent(song.songKey, song)
        }
        duplicates = if (result.size == before) duplicates + 1 else 0
        val next = data.nextCursor(offset, rows.length(), 200)
        if (next == null) {
            require(data.optInt("total", 0) <= offset + rows.length() || data.optInt("nextOffset") >= data.optInt("total"))
            break
        }
        require(duplicates < 2) { "连续返回重复页" }
        offset = next
    }
    return successful.associateWith { id -> result.values.filter { it.sourceId == id } }
}

internal suspend fun LocalPluginEngine.fetchAccountLibrary(sourceId: String): AccountLibrary? {
    val (rec, host) = findHostForSource(sourceId) ?: return null
    if (!host.hasCapability(rec.sourceId, "library@1")) return null
    var denied = false
    suspend fun invoke(method: String, args: JSONArray = JSONArray()): Any? = try {
        host.invoke(rec.sourceId, "library@1", method, args)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        if (e.message?.contains(Regex("权限|未登录|forbidden|unauthorized|permission_denied|\\b40[13]\\b", RegexOption.IGNORE_CASE)) == true) denied = true
        null
    }
    val paged = host.supports(sourceId, "library@1", "getLikedSongsPage")
    val lists = invoke("getUserPlaylists")
    val root = if (lists == null || !paged) invoke("getUserLibrary") as? JSONObject ?: JSONObject() else JSONObject()
    if (lists != null) root.put("playlists", lists)
    if (!paged && !root.has("likedSongs")) root.put("likedSongs", invoke("getLikedSongs"))
    val summary = parseAccountLibrary(root, rec.sourceId) { parsePluginPlaylist(it, rec) }
    if (denied || summary?.restricted == true) return AccountLibrary(null, null, restricted = true)
    if (!paged) return summary
    val songs = optional {
        collectLikes(listOf(sourceId)) { offset ->
            val args = JSONArray().put(offset).put(200).put(offset == 0)
            invoke("getLikedSongsPage", args) as JSONObject
        }[sourceId]
    }
    return if (denied) AccountLibrary(null, null, restricted = true) else AccountLibrary(summary?.playlists, songs)
}

private suspend fun BridgeApiClient.remoteLikes(ids: List<String>, endpoint: String): Map<String, List<SongModel>> {
    val encoded = URLEncoder.encode(ids.joinToString(","), "UTF-8")
    val route = if (ids.size == 1) "/api/sources/$encoded/liked-songs?" else "/api/favorites/liked-songs?sources=$encoded&"
    return collectLikes(ids) { offset ->
        request("GET", "${route}sort=platform&limit=200&offset=$offset&refresh=${offset == 0}",
            readTimeoutMs = 60_000, expectedBaseUrl = endpoint)
    }
}

private fun BridgeApiClient.remoteLibrary(source: String, endpoint: String): AccountLibrary? {
    val encoded = URLEncoder.encode(source, "UTF-8")
    val (status, data) = requestRaw("GET", "/api/sources/$encoded/library?summary=true", expectedBaseUrl = endpoint)
    if (status == 401 || status == 403) return AccountLibrary(null, null, restricted = true)
    if (status !in 200..299) return null
    return parseAccountLibrary(data, source) { parsePlaylistObject(it, source) }
}

suspend fun BridgeApiClient.fetchAccountLibrary(sourceId: String): AccountLibrary? = withContext(Dispatchers.IO) {
    if (!remoteBridgeOnline) return@withContext optional { pluginEngine.fetchAccountLibrary(sourceId) }
    val endpoint = baseUrl
    val summary = optional { remoteLibrary(sourceId, endpoint) }
    if (summary?.restricted == true) return@withContext summary
    val songs = optional { remoteLikes(listOf(sourceId), endpoint)[sourceId] }
    AccountLibrary(summary?.playlists, songs)
}

// 聚合请求共享一次全量拉取，失败的平台保留上次快照，可通过单源接口单独重试。
suspend fun BridgeApiClient.withLibraryLoader(
    platforms: List<PlatformAccountModel>,
    onPlaylists: (String, List<PlaylistItemModel>) -> Unit = { _, _ -> },
    sync: suspend (suspend (String) -> AccountLibrary?) -> Unit,
) = coroutineScope {
    val ids = platforms.filter { it.enabled && it.loggedIn && it.hasLibrary }.map { it.sourceId }.distinct()
    if (!remoteBridgeOnline || ids.isEmpty()) return@coroutineScope sync(::fetchAccountLibrary)
    val endpoint = baseUrl
    val songs = async(Dispatchers.IO) { optional { remoteLikes(ids, endpoint) } }
    sync { source ->
        val lists = withContext(Dispatchers.IO) { optional { remoteLibrary(source, endpoint) } }
        if (lists?.restricted == true) return@sync lists
        lists?.playlists?.let { onPlaylists(source, it) }
        AccountLibrary(lists?.playlists, songs.await()?.get(source))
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
