// 以来源和实体 ID 绑定详情请求，分页插件与旧版完整详情共用元数据和切片逻辑。
package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

enum class DetailKind(val method: String, val entity: String, val limit: Int = 50) {
    PLAYLIST("getPlaylistTracksPage", "playlist"),
    ALBUM("getAlbumTracksPage", "album"),
    ARTIST_SONGS("getArtistSongs", "artist"),
    ARTIST_ALBUMS("getArtistAlbums", "artist", 30)
}

data class DetailTarget(
    val source: String,
    val id: String,
    val name: String,
    val kind: DetailKind,
    val cover: String? = null,
    val artist: String = "",
    val artistId: String = "",
    val count: Int = 0,
    val publishDate: String = "",
    val playlist: PlaylistItemModel? = null,
) {
    val valid get() = source.isNotBlank() && source != "local" && id.isNotBlank() && id != "null"
    val key get() = "$source:$id"
}

data class DetailPage(
    val songs: List<SongModel>,
    val albums: List<AlbumItemModel>,
    val next: Int?,
    val total: Int,
    val name: String,
    val cover: String?,
    val referer: String?,
    val description: String,
    val artist: String,
    val artistId: String,
    val publishDate: String,
    val company: String,
    val aliases: List<String>,
    val music: DetailMusicInfo,
)

internal fun detailCover(raw: String?, endpoint: String = ""): String? {
    val url = raw?.replace("{size}", "800")?.replace("{w}", "900")?.replace("{h}", "900") ?: return null
    return if (url.startsWith("/api/proxy/image?")) endpoint + url else DirectHttp.normalizeHttpsUrl(url)
}

internal fun parseDetailPage(
    data: JSONObject,
    target: DetailTarget,
    offset: Int,
    legacy: Boolean = false,
    endpoint: String = "",
): DetailPage {
    val kind = target.kind
    require(target.valid && data.optCleanString("sourceId", target.source) == target.source)
    require(data.optCleanString("id", target.id) == target.id)
    require(data.optCleanString("kind", kind.name.lowercase()) in listOf(kind.name.lowercase(), kind.entity))
    val artistAlbums = kind == DetailKind.ARTIST_ALBUMS
    val meta = data.optJSONObject("meta")
    val entity = data.optJSONObject(kind.entity) ?: meta?.optJSONObject(kind.entity)
    val objects = listOfNotNull(meta, entity, data, data.optJSONObject("info"), data.optJSONObject("result"),
        meta?.optJSONObject("info"))
    fun text(vararg keys: String) = objects.firstNotNullOfOrNull { obj ->
        keys.firstNotNullOfOrNull { key -> (obj.opt(key) as? String)?.trim()?.takeIf { it.isNotBlank() && it != "null" } }
    }.orEmpty()
    val fields = if (artistAlbums) listOf("albums", "items") else listOf("items", "tracks", "songs", "hotSongs", "list")
    val rows = (listOf(data) + objects).firstNotNullOfOrNull { obj -> fields.firstNotNullOfOrNull(obj::optJSONArray) }
        ?: if (legacy && kind.entity == "artist") JSONArray() else error("缺少详情列表")
    val end = if (legacy) minOf(offset + kind.limit, rows.length()) else rows.length()
    val start = if (legacy) offset else 0
    val next = if (legacy) end.takeIf { it < rows.length() } else data.nextCursor(offset, rows.length(), kind.limit)
    val songs = mutableListOf<SongModel>()
    val albums = mutableListOf<AlbumItemModel>()
    val tags = linkedSetOf<String>()
    val years = mutableListOf<Int>()
    val trackGenres = linkedMapOf<String, List<String>>()
    for (i in start until end) {
        val item = rows.optJSONObject(i) ?: continue
        if (item.optCleanString("sourceId", target.source) != target.source) continue
        if (artistAlbums) {
            parseAlbumSummaryJson(item, target.source)?.let { albums.add(it.copy(coverUrl = detailCover(it.coverUrl, endpoint))) }
        } else {
            val song = parsePluginSong(item, target.source)
            if (song.title.isBlank() || song.id.isBlank()) continue
            songs.add(song.copy(coverUrl = detailCover(song.coverUrl, endpoint)))
            if (offset == 0 && songs.size <= kind.limit) {
                val sources = listOfNotNull(item, item.optJSONObject("data") ?: item.optJSONObject("extra"), item.optJSONObject("album"))
                sources.forEach { tags.addAll(it.musicTags()) }
                // 分母包括无标签曲目，专辑和无法溯源的扁平标签不得成为独立曲目票。
                if (kind == DetailKind.ARTIST_SONGS && trackGenres.size < kind.limit) {
                    val direct = listOfNotNull(item, item.optJSONObject("data") ?: item.optJSONObject("extra"))
                    trackGenres.putIfAbsent(song.songKey, direct.flatMap { it.genres() }.distinct())
                }
                sources.firstNotNullOfOrNull { it.musicYear() }?.let(years::add)
            }
        }
    }
    val cover = text("avatarUrl", "coverUrl", "coverImgUrl", "artworkUrl", "picUrl", "imgUrl", "img",
        "avatar", "cover", "pic", "logo", "face", "sizable_avatar", "sizable_cover").ifEmpty {
        objects.firstNotNullOfOrNull { it.optJSONObject("artwork")?.optCleanStringOrNull("url") }.orEmpty()
    }
    val countKey = if (artistAlbums) "albumSize" else "trackCount"
    val total = data.optInt("total", objects.firstNotNullOfOrNull { obj ->
        obj.optInt(countKey, obj.optInt(if (artistAlbums) "albumCount" else "musicSize")).takeIf { it > 0 }
    } ?: if (legacy || next == null) offset + end - start else target.count)
    val artist = objects.firstNotNullOfOrNull { it.optJSONObject("artist") ?: it.optJSONArray("artists")?.optJSONObject(0) }
    return DetailPage(
        songs, albums, next, total, text("name", "title").ifBlank { target.name },
        detailCover(cover.ifBlank { target.cover }, endpoint)
            ?: songs.firstOrNull()?.coverUrl?.takeUnless { kind.entity == "artist" },
        text("coverReferer", "avatarReferer").ifBlank { null },
        text("briefDesc", "description", "bio", "intro", "desc", "summary", "profile", "copywriter")
            .ifBlank { target.playlist?.copywriter.orEmpty() },
        text("artistName").ifBlank { artist?.optCleanString("name").orEmpty().ifBlank { target.artist } },
        objects.firstNotNullOfOrNull { it.optCleanStringOrNull("artistId") }
            ?: artist?.optCleanStringOrNull("id") ?: target.artistId,
        text("publishDate", "releaseDate").ifBlank {
            objects.firstNotNullOfOrNull { it.musicYear() }?.toString() ?: target.publishDate
        },
        text("company", "label"),
        objects.flatMap { it.musicLabels("aliases", "alias") }.distinct(),
        DetailMusicInfo(
            tags = (objects.flatMap { it.musicTags() } + target.playlist?.music?.tags.orEmpty()).distinct(),
            subtitle = text("subtitle", "subTitle").ifBlank { target.playlist?.music?.subtitle.orEmpty() },
            trackTags = tags.toList(),
            releaseYears = years,
            genres = objects.flatMap { it.genres() }.distinct(),
            trackGenres = trackGenres,
        ),
    )
}

class DetailReader(private val bridge: BridgeApiClient, private val target: DetailTarget) {
    private val endpoint = bridge.baseUrl.takeIf { bridge.remoteBridgeOnline }
    private var full: JSONObject? = null

    // 部分直连插件的作品页只有曲目，首批展示后再从同一歌手详情补齐高清头像和简介。
    suspend fun artistMetadata(): DetailPage? = withContext(Dispatchers.IO) {
        if (endpoint != null || full != null || target.kind != DetailKind.ARTIST_SONGS) return@withContext null
        val (_, host) = bridge.pluginEngine.findHostForSource(target.source) ?: return@withContext null
        if (!host.supports(target.source, "catalog@1", "getArtistDetail")) return@withContext null
        val entity = JSONObject().put("id", target.id).put("sourceId", target.source).put("name", target.name)
        val value = host.invoke(target.source, "catalog@1", "getArtistDetail", JSONArray().put(entity)) as? JSONObject
            ?: return@withContext null
        parseDetailPage(value, target, 0, legacy = true)
    }

    suspend fun read(offset: Int): DetailPage = withContext(Dispatchers.IO) {
        require(target.valid)
        val kind = target.kind
        val entity = JSONObject().put("sourceId", target.source).put("id", target.id)
            .put("name", target.name).put("artist", target.artist)
        val data = full ?: if (endpoint != null) {
            val body = entity.put("kind", kind.name.lowercase()).put("offset", offset).put("limit", kind.limit)
            val (code, result) = bridge.requestRaw("POST", "/api/detail/page", body.toString(), expectedBaseUrl = endpoint)
            if (offset == 0 && (code in listOf(404, 405) || code == 200 && result.length() == 0)) {
                body.put("kind", kind.entity)
                bridge.request("POST", "/api/detail", body.toString(), expectedBaseUrl = endpoint)
                    .getJSONObject("detail").also { full = it }
            } else {
                check(code in 200..299)
                result
            }
        } else {
            check(!bridge.remoteBridgeOnline)
            val (_, host) = bridge.pluginEngine.findHostForSource(target.source) ?: error("来源不可用")
            if (host.supports(target.source, "catalog@1", kind.method)) {
                val args = JSONArray().put(entity).put(offset).put(kind.limit).put(false)
                when (val response = host.invoke(target.source, "catalog@1", kind.method, args)) {
                    is JSONArray -> JSONObject().put("items", response)
                    is JSONObject -> response
                    else -> error("缺少详情列表")
                }
            } else {
                val method = "get" + kind.entity.replaceFirstChar { it.uppercase() } + "Detail"
                val cap = listOf("catalog@1", "${kind.entity}@1", "detail@1").first {
                    host.supports(target.source, it, method)
                }
                val args = JSONArray().put(if (cap == "catalog@1") entity else target.id)
                (host.invoke(target.source, cap, method, args) as JSONObject).also { full = it }
            }
        }
        parseDetailPage(data, target, offset, full != null, endpoint.orEmpty())
    }
}
