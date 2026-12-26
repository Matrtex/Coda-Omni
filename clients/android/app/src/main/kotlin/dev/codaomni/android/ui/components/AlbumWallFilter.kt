// Android 搜索专辑墙真实音乐专辑准入过滤器：剔除个人歌单、UGC 合集、电台/播客/伴奏/占位图封面并按封面去重。

package dev.codaomni.android.ui.components

import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.SongModel

object AlbumWallFilter {
    private val BLOCKED_NAME_TOKENS = listOf(
        "歌单", "播放列表", "收藏夹", "我喜欢的", "私人雷达", "每日推荐", "日推", "红心",
        "自建", "网友自制", "个人收藏", "合集", "合辑", "大合集", "精选集", "串烧", "慢摇",
        "土嗨", "喊麦", "车载", "广场舞", "铃声", "彩铃", "抖音热歌", "抖音神曲", "网红神曲",
        "网络热歌", "热歌榜", "飙升榜", "新歌榜", "原创榜", "排行榜", "榜单",
        "电台", "播客", "有声书", "听书", "相声", "评书", "小品", "白噪音", "助眠", "冥想",
        "催眠", "asmr", "故事汇", "伴奏", "消音", "纯伴奏", "dj版", "dj舞曲", "dj串烧",
        "playlist", "compilation", "mixtape", "podcast", "audiobook", "karaoke",
        "ringtone", "white noise", "sleep sounds", "radio show", "top 100", "top 50",
        "my favorites", "liked songs",
    )

    private val BLOCKED_EXACT_NAMES = setOf(
        "未知专辑", "unknown album", "unknown", "默认专辑", "未命名", "未命名专辑",
        "单曲", "single", "本地音乐", "local music", "音乐", "music", "歌曲", "默认",
    )

    private val BLOCKED_EXACT_ARTISTS = setOf(
        "群星", "华语群星", "欧美群星", "日韩群星", "various artists", "various",
        "网络歌手", "未知歌手", "unknown artist", "unknown", "dj",
        "官方歌单", "编辑精选", "电台", "播客", "歌单", "music editorial", "apple music",
    )

    private val BLOCKED_ARTIST_TOKENS = listOf(
        "歌单", "电台", "播客", "合集", "排行榜", "编辑精选", "playlist", "editorial", "podcast",
    )

    private val BLOCKED_COVER_TOKENS = listOf(
        "default_album", "default-album", "no_cover", "nocover", "placeholder",
        "playlist_default", "user_avatar", "/playlist/", "ugc_playlist",
    )

    private val AUDIO_EXTENSIONS = listOf(
        ".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".alac", ".ape",
    )

    /** 判断封面地址是否为可用于专辑墙的高质量真实封面（非空且非占位图/歌单默认图）。 */
    fun hasValidCoverUrl(coverUrl: String?): Boolean {
        val trimmed = coverUrl?.trim().orEmpty()
        if (trimmed.length < 6) return false
        val lower = trimmed.lowercase()
        return BLOCKED_COVER_TOKENS.none { lower.contains(it) }
    }

    /** 归一化封面去重键（移除尺寸/裁剪查询参数），避免同张封面重复上墙。 */
    fun normalizeCoverKey(coverUrl: String?): String {
        val trimmed = coverUrl?.trim().orEmpty()
        if (trimmed.isEmpty()) return ""
        val wrapped = trimmed.substringAfter("/api/proxy/image?", "").split('&').firstOrNull { it.startsWith("url=") }
        val raw = if (wrapped == null) trimmed else runCatching {
            java.net.URLDecoder.decode(wrapped.substringAfter('='), "UTF-8")
        }.getOrDefault(trimmed)
        return raw.lowercase().removePrefix("https:").removePrefix("http:").removePrefix("//")
            .substringBefore('?').substringBefore('#')
    }

    /** 校验专辑条目是否为真实音乐专辑（剔除个人歌单、UGC 合集、电台/播客及缺专辑 ID 的在线假专辑）。 */
    fun isRealMusicAlbum(album: AlbumItemModel): Boolean {
        if (!hasValidCoverUrl(album.coverUrl)) return false
        val isLocal = album.sourceId.equals("local", ignoreCase = true)
        if (!isLocal && album.id.isBlank()) return false
        if (!isCleanAlbumName(album.name)) return false
        if (!isLocal && !isCleanAlbumArtist(album.artistName)) return false
        return true
    }

    /** 仅当歌曲明确归属于真实音乐专辑时才提取专辑项，绝不拿单曲标题冒充专辑名。 */
    fun extractRealAlbumFromSong(song: SongModel): AlbumItemModel? {
        if (!hasValidCoverUrl(song.coverUrl)) return null
        val isLocal = song.sourceId.equals("local", ignoreCase = true)
        val albumName = song.albumName.trim()
        val albumId = song.albumId.trim()
        if (albumName.isEmpty()) return null
        if (!isLocal && albumId.isEmpty()) return null
        val candidate = AlbumItemModel(
            id = albumId,
            sourceId = song.sourceId,
            name = albumName,
            artistName = song.artistText,
            coverUrl = song.coverUrl,
            artistId = song.artistId,
        )
        return candidate.takeIf { isRealMusicAlbum(it) }
    }

    /** 过滤并按专辑键与归一化封面 URL 双重去重，返回纯净的真实音乐专辑列表。 */
    fun filterRealAlbums(candidates: Iterable<AlbumItemModel>): List<AlbumItemModel> {
        val out = ArrayList<AlbumItemModel>()
        val seenAlbums = HashSet<String>()
        val seenCovers = HashSet<String>()
        val seenEditions = HashSet<Pair<String, String>>()
        for (al in candidates) {
            if (!isRealMusicAlbum(al)) continue
            val albumKey = if (al.id.isNotBlank()) {
                "${al.sourceId.lowercase()}:${al.id.lowercase()}"
            } else {
                "${al.name.trim().lowercase()}|${al.artistName.trim().lowercase()}"
            }
            val coverKey = normalizeCoverKey(al.coverUrl)
            val edition = al.name.trim().lowercase() to al.artistName.trim().lowercase()
            if (albumKey in seenAlbums || coverKey in seenCovers || edition in seenEditions) continue
            seenAlbums.add(albumKey)
            seenCovers.add(coverKey)
            seenEditions.add(edition)
            out.add(al)
        }
        return out
    }

    private fun isCleanAlbumName(raw: String): Boolean {
        val name = raw.trim()
        if (name.isEmpty() || name.length > 96) return false
        val lower = name.lowercase()
        if (lower in BLOCKED_EXACT_NAMES) return false
        if (AUDIO_EXTENSIONS.any { lower.endsWith(it) }) return false
        return BLOCKED_NAME_TOKENS.none { lower.contains(it) }
    }

    private fun isCleanAlbumArtist(raw: String): Boolean {
        val artist = raw.trim()
        if (artist.isEmpty()) return false
        val lower = artist.lowercase()
        if (lower in BLOCKED_EXACT_ARTISTS) return false
        return BLOCKED_ARTIST_TOKENS.none { lower.contains(it) }
    }
}
