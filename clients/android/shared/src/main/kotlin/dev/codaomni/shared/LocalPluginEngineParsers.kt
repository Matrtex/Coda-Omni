// Android 端本地纯插件引擎 JSON 模型解析辅助（单曲、歌单、专辑、歌手详情与多源轮询交错合并）。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject

internal fun songToPluginJson(song: SongModel): JSONObject = JSONObject()
    .put("id", song.id)
    .put("sourceId", song.sourceId)
    .put("title", song.title)
    .put("artists", song.artistText)
    .put("artistId", song.artistId)
    .put("likedAt", song.likedAt)
    .put("coverReferer", song.coverReferer)
    .put("albumId", song.albumId)
    .put("albumName", song.albumName)
    .put("album", JSONObject().put("id", song.albumId).put("name", song.albumName))
    .put("durationMs", song.durationMs)
    .put("coverUrl", song.coverUrl ?: "")
    .apply {
        if (!song.kind.isNullOrBlank()) put("kind", song.normalizedKind)
        if (song.artistId.isNotEmpty()) put("artistId", song.artistId)
        if (song.cid != 0L) put("cid", song.cid)
        song.previewUrl?.let { put("previewUrl", it) }
        // 数字 ID 与扩展字段按插件原类型回传，来源始终使用当前歌曲的来源。
        song.pluginFieldsJson?.let { json ->
            val fields = runCatching { JSONObject(json) }.getOrNull() ?: return@let
            for (key in fields.keys()) {
                if (key != "sourceId" && (key != "id" || fields.optString(key) == song.id)) put(key, fields.get(key))
            }
        }
        if (!song.extraJson.isNullOrBlank()) {
            runCatching {
                val data = JSONObject(song.extraJson)
                put("data", data)
                data.optCleanStringOrNull("lxSource")?.let { put("lxSource", it) }
            }
        }
    }

internal fun parsePluginSong(s: JSONObject, fallbackSource: String): SongModel {
    val artistsRaw = s.opt("artists") ?: s.opt("artistText")
    val source = s.optCleanString("sourceId", fallbackSource)
    val artists = if (artistsRaw is JSONArray) (0 until artistsRaw.length()).mapNotNull { i ->
        parseArtistSummaryJson(artistsRaw.optJSONObject(i), source)?.copy(sourceId = source)
    } else emptyList()
    val artistText = when (artistsRaw) {
        is String -> artistsRaw.trim().takeIf { it.isNotEmpty() && !it.equals("null", true) } ?: "未知歌手"
        is JSONArray -> buildList {
            for (i in 0 until artistsRaw.length()) {
                val n = artistsRaw.optJSONObject(i)?.optCleanString("name") ?: artistsRaw.optString(i).trim()
                if (n.isNotBlank() && !n.equals("null", true)) add(n)
            }
        }.joinToString(" / ").ifBlank { "未知歌手" }
        else -> "未知歌手"
    }
    val albumObj = s.optJSONObject("album")
    val albumName = albumObj?.optCleanStringOrNull("name")
        ?: s.optCleanStringOrNull("albumName")
        ?: (s.opt("album") as? String)?.trim()?.takeIf { it.isNotEmpty() && !it.equals("null", true) }
        ?: ""
    val dataObj = s.optJSONObject("data") ?: s.optJSONObject("extra") ?: JSONObject()
    s.optCleanStringOrNull("lxSource")?.let { dataObj.put("lxSource", it) }
    val fields = JSONObject()
    for (key in s.keys()) {
        when (key) {
            "sourceId", "title", "durationMs", "coverUrl", "data", "coverReferer", "localUri",
            "artistText", "likedAt", "popularity", "previewUrl", "cid", "albumName", "kind" -> continue
            "artists", "artistId", "albumId" -> if (s.opt(key) is String) continue
            "album" -> if (albumObj != null && albumObj.length() == 2 &&
                albumObj.opt("id") is String && albumObj.opt("name") is String) continue
            "id" -> if (s.opt(key) !is Number) continue
        }
        fields.put(key, s.get(key))
    }
    val parsedKind = s.optCleanStringOrNull("kind")?.lowercase()?.takeIf {
        it == "song" || it == "cloud" || it == "local"
    }
    return SongModel(
        id = s.optCleanString("id"),
        sourceId = s.optCleanString("sourceId", fallbackSource),
        title = s.optCleanString("title"),
        artistText = artistText,
        albumName = albumName,
        durationMs = s.optLong("durationMs", 0L),
        coverUrl = detailCover(s.optCleanStringOrNull("coverUrl")),
        artists = artists,
        artistId = s.optCleanString("artistId").ifBlank { artists.firstOrNull()?.id.orEmpty() },
        likedAt = parseLikedTime(s.opt("likedAt") ?: s.opt("addedAt") ?: dataObj.opt("likedAt")),
        popularity = (s.opt("popularity") as? Number)?.toDouble()?.takeIf { it in 0.0..100.0 }?.toInt(),
        albumId = s.optCleanString("albumId", albumObj?.optCleanString("id").orEmpty()),
        extraJson = dataObj.takeIf { it.length() > 0 }?.toString(),
        pluginFieldsJson = fields.takeIf { it.length() > 0 }?.toString(),
        previewUrl = s.optCleanStringOrNull("previewUrl"),
        cid = s.optLong("cid"),
        coverReferer = s.optCleanStringOrNull("coverReferer"),
        kind = parsedKind,
    )
}

internal fun parsePluginPlaylist(p: JSONObject?, rec: InstalledLocalPlugin): PlaylistItemModel? {
    if (p == null) return null
    val id = p.optCleanString("id")
    val name = p.optCleanString("name").ifBlank { p.optCleanString("title") }
    if (id.isEmpty() || name.isEmpty()) return null
    val sub = p.optBoolean("isSubscribed", p.optBoolean("subscribed", false))
    return PlaylistItemModel(
        id = id,
        sourceId = p.optCleanString("sourceId", rec.sourceId),
        sourceName = p.optCleanString("sourceName", rec.name),
        shortName = rec.shortName,
        sourceOrder = rec.order,
        name = name,
        coverUrl = DirectHttp.normalizeHttpsUrl(p.optCleanStringOrNull("coverUrl")),
        copywriter = p.optCleanString("copywriter"),
        trackCount = p.optInt("trackCount", 0),
        isPersonalized = p.optBoolean("isPersonalized", false),
        isCloud = true,
        groupName = p.optCleanString("groupName").ifBlank { if (sub) "收藏的歌单" else "创建的歌单" },
        isSubscribed = sub,
        music = p.summaryMusicInfo(),
    )
}

internal fun parsePluginAlbum(a: JSONObject?, fallbackSource: String): AlbumItemModel? {
    if (a == null) return null
    val id = a.optCleanString("id")
    val name = a.optCleanString("name").ifBlank { a.optCleanString("title") }
    if (id.isEmpty() || name.isEmpty()) return null
    return AlbumItemModel(
        id = id,
        sourceId = a.optCleanString("sourceId", fallbackSource),
        name = name,
        artistName = a.optCleanString("artistName", "未知歌手"),
        coverUrl = DirectHttp.normalizeHttpsUrl(a.optCleanStringOrNull("coverUrl")),
        publishDate = a.optCleanString("publishDate"),
        trackCount = a.optInt("trackCount", 0),
        artistId = a.optCleanString("artistId"),
    )
}

internal fun <T> interleaveBuckets(buckets: List<List<T>>): List<T> {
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
