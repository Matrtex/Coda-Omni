// 搜索专辑墙真实音乐专辑准入过滤器：彻底剔除个人歌单、UGC 合集、电台/播客/伴奏/占位图封面并按封面去重。

using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public static class AlbumWallFilter
{
    private static readonly string[] BlockedNameTokens =
    [
        "歌单", "播放列表", "收藏夹", "我喜欢的", "私人雷达", "每日推荐", "日推", "红心",
        "自建", "网友自制", "个人收藏", "合集", "合辑", "大合集", "精选集", "串烧", "慢摇",
        "土嗨", "喊麦", "车载", "广场舞", "铃声", "彩铃", "抖音热歌", "抖音神曲", "网红神曲",
        "网络热歌", "热歌榜", "飙升榜", "新歌榜", "原创榜", "排行榜", "榜单",
        "电台", "播客", "有声书", "听书", "相声", "评书", "小品", "白噪音", "助眠", "冥想",
        "催眠", "asmr", "故事汇", "伴奏", "消音", "纯伴奏", "dj版", "dj舞曲", "dj串烧",
        "playlist", "compilation", "mixtape", "podcast", "audiobook", "karaoke",
        "ringtone", "white noise", "sleep sounds", "radio show", "top 100", "top 50",
        "my favorites", "liked songs"
    ];

    private static readonly HashSet<string> BlockedExactNames = new(StringComparer.OrdinalIgnoreCase)
    {
        "未知专辑", "unknown album", "unknown", "默认专辑", "未命名", "未命名专辑",
        "单曲", "single", "本地音乐", "local music", "音乐", "music", "歌曲", "默认"
    };

    private static readonly HashSet<string> BlockedExactArtists = new(StringComparer.OrdinalIgnoreCase)
    {
        "群星", "华语群星", "欧美群星", "日韩群星", "various artists", "various",
        "网络歌手", "未知歌手", "unknown artist", "unknown", "dj",
        "官方歌单", "编辑精选", "电台", "播客", "歌单", "music editorial", "apple music"
    };

    private static readonly string[] BlockedArtistTokens =
    [
        "歌单", "电台", "播客", "合集", "排行榜", "编辑精选", "playlist", "editorial", "podcast"
    ];

    private static readonly string[] BlockedCoverTokens =
    [
        "default_album", "default-album", "no_cover", "nocover", "placeholder",
        "playlist_default", "user_avatar", "/playlist/", "ugc_playlist"
    ];

    private static readonly string[] AudioFileExtensions =
    [
        ".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".alac", ".ape"
    ];

    /// 判断封面地址是否为可用于专辑墙的高质量真实封面（非空且非占位图/歌单默认图）。
    public static bool HasValidCoverUrl(string? coverUrl)
    {
        if (string.IsNullOrWhiteSpace(coverUrl)) return false;
        var trimmed = coverUrl.Trim();
        if (trimmed.Length < 6) return false;
        var lower = trimmed.ToLowerInvariant();
        for (var i = 0; i < BlockedCoverTokens.Length; i++)
        {
            if (lower.Contains(BlockedCoverTokens[i], StringComparison.Ordinal)) return false;
        }
        return true;
    }

    /// 归一化封面去重键（去掉尺寸/裁剪查询参数），避免同一张真实封面因多条发行记录重复刷屏。
    public static string NormalizeCoverKey(string? coverUrl)
    {
        if (string.IsNullOrWhiteSpace(coverUrl)) return string.Empty;
        var trimmed = coverUrl.Trim();
        var qIdx = trimmed.IndexOfAny(['?', '#']);
        return (qIdx > 0 ? trimmed[..qIdx] : trimmed).ToLowerInvariant();
    }

    /// 校验专辑条目是否为真实音乐专辑（剔除个人歌单、UGC 合集、电台/播客、缺专辑 ID 的在线假专辑）。
    public static bool IsRealMusicAlbum(AlbumItem? album)
    {
        if (album is null) return false;
        if (!HasValidCoverUrl(album.CoverUrl)) return false;

        var isLocal = string.Equals(album.SourceId, "local", StringComparison.OrdinalIgnoreCase);
        if (!isLocal && string.IsNullOrWhiteSpace(album.Id)) return false;

        if (!IsCleanAlbumName(album.Name)) return false;
        if (!isLocal && !IsCleanAlbumArtist(album.ArtistName)) return false;
        return true;
    }

    /// 仅当歌曲明确归属于真实音乐专辑时才提取专辑项（绝不拿单曲标题冒充专辑名，也不收录个人歌单/UGC）。
    public static bool TryCreateRealAlbumFromSong(SongItem? song, out AlbumItem album)
    {
        album = null!;
        if (song is null || !HasValidCoverUrl(song.CoverUrl)) return false;

        var isLocal = string.Equals(song.SourceId, "local", StringComparison.OrdinalIgnoreCase);
        var albumName = song.AlbumName?.Trim() ?? string.Empty;
        var albumId = song.AlbumId?.Trim() ?? string.Empty;
        if (string.IsNullOrWhiteSpace(albumName)) return false;
        if (!isLocal && string.IsNullOrWhiteSpace(albumId)) return false;

        var candidate = new AlbumItem
        {
            Id = albumId,
            SourceId = song.SourceId,
            SourceName = song.SourceName,
            Name = albumName,
            ArtistName = song.ArtistText,
            CoverUrl = song.CoverUrl
        };
        if (!IsRealMusicAlbum(candidate)) return false;
        album = candidate;
        return true;
    }

    /// 过滤并按专辑键与归一化封面 URL 双重去重，返回纯净的真实音乐专辑列表。
    public static List<AlbumItem> FilterRealAlbums(IEnumerable<AlbumItem> candidates)
    {
        var result = new List<AlbumItem>();
        var seenAlbumKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var seenCoverKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (var al in candidates)
        {
            if (!IsRealMusicAlbum(al)) continue;
            var albumKey = !string.IsNullOrWhiteSpace(al.Id)
                ? $"{al.SourceId}:{al.Id}"
                : $"{al.Name.Trim()}|{al.ArtistName.Trim()}";
            var coverKey = NormalizeCoverKey(al.CoverUrl);
            if (!seenAlbumKeys.Add(albumKey)) continue;
            if (!string.IsNullOrEmpty(coverKey) && !seenCoverKeys.Add(coverKey)) continue;
            result.Add(al);
        }
        return result;
    }

    private static bool IsCleanAlbumName(string? rawName)
    {
        var name = rawName?.Trim() ?? string.Empty;
        if (name.Length == 0 || name.Length > 96) return false;
        if (BlockedExactNames.Contains(name)) return false;

        var lower = name.ToLowerInvariant();
        for (var i = 0; i < AudioFileExtensions.Length; i++)
        {
            if (lower.EndsWith(AudioFileExtensions[i], StringComparison.Ordinal)) return false;
        }
        for (var i = 0; i < BlockedNameTokens.Length; i++)
        {
            if (lower.Contains(BlockedNameTokens[i], StringComparison.Ordinal)) return false;
        }
        return true;
    }

    private static bool IsCleanAlbumArtist(string? rawArtist)
    {
        var artist = rawArtist?.Trim() ?? string.Empty;
        if (artist.Length == 0) return false;
        if (BlockedExactArtists.Contains(artist)) return false;

        var lower = artist.ToLowerInvariant();
        for (var i = 0; i < BlockedArtistTokens.Length; i++)
        {
            if (lower.Contains(BlockedArtistTokens[i], StringComparison.Ordinal)) return false;
        }
        return true;
    }
}
