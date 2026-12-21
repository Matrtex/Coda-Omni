// Bridge 媒体能力客户端：聚合推荐、搜索、音频流解析、歌词、评论与跨端快照同步。

using System.Net.Http.Json;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeMediaClient
{
    private readonly BridgeHttpTransport _transport;

    public BridgeMediaClient(BridgeHttpTransport transport)
    {
        _transport = transport;
    }

    public async Task<List<SongItem>> FetchRecommendAsync(string? pluginId = null)
    {
        var list = new List<SongItem>();
        var path = string.IsNullOrWhiteSpace(pluginId)
            ? "/api/recommend"
            : $"/api/recommend?pluginId={Uri.EscapeDataString(pluginId)}";
        using var doc = await _transport.GetJsonAsync(path);
        if (doc is null || !doc.RootElement.TryGetProperty("tracks", out var arr)) return list;

        foreach (var s in arr.EnumerateArray())
        {
            list.Add(BridgeHttpTransport.ParseSongElement(s, "plugin"));
        }
        return list;
    }

    public async Task<List<SongItem>> AggregateSearchSongsAsync(string keyword)
    {
        var list = new List<SongItem>();
        using var doc = await _transport.PostJsonAsync("/api/aggregate/search", new
        {
            keyword,
            type = "songs",
            limit = 25,
            offset = 0
        });
        if (doc is null || !doc.RootElement.TryGetProperty("results", out var buckets)) return list;

        foreach (var b in buckets.EnumerateArray())
        {
            var srcId = b.GetProperty("sourceId").GetString() ?? "plugin";
            if (!b.TryGetProperty("items", out var items)) continue;
            foreach (var s in items.EnumerateArray())
            {
                list.Add(BridgeHttpTransport.ParseSongElement(s, srcId));
            }
        }
        return list;
    }

    public async Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless")
    {
        using var doc = await _transport.PostJsonAsync("/api/playback/resolve", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            quality
        });
        if (doc is null || !doc.RootElement.TryGetProperty("audio", out var audio)) return null;
        var proxied = audio.TryGetProperty("proxiedUrl", out var pEl) ? pEl.GetString() : null;
        var rawUrl = audio.TryGetProperty("url", out var uEl) ? uEl.GetString() : null;
        var url = !string.IsNullOrWhiteSpace(proxied)
            ? (proxied.StartsWith("http", StringComparison.OrdinalIgnoreCase) ? proxied : _transport.BuildUrl(proxied))
            : rawUrl;
        if (string.IsNullOrWhiteSpace(url)) return null;
        var q = audio.TryGetProperty("quality", out var qEl) ? qEl.GetString() ?? quality : quality;
        double? br = audio.TryGetProperty("bitrate", out var bEl) && bEl.ValueKind == JsonValueKind.Number ? bEl.GetDouble() : null;
        return (url, FormatHelpers.FormatQualityLabel(q, br));
    }

    public async Task<(string? Lrc, string? Translation, string? Romanization)> ResolveLyricsAsync(SongItem song)
    {
        using var doc = await _transport.PostJsonAsync("/api/lyrics/resolve", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            allowCommunityFallback = true
        });
        if (doc is null || !doc.RootElement.TryGetProperty("lyrics", out var lyr) || lyr.ValueKind != JsonValueKind.Object)
        {
            return (null, null, null);
        }
        string? lrc = null;
        if (lyr.TryGetProperty("main", out var mainObj) && mainObj.ValueKind == JsonValueKind.Object && mainObj.TryGetProperty("text", out var mTxt))
        {
            lrc = mTxt.GetString();
        }
        if (string.IsNullOrWhiteSpace(lrc) && lyr.TryGetProperty("lrc", out var l)) lrc = l.GetString();
        var trans = lyr.TryGetProperty("translation", out var t) ? t.GetString() : null;
        var roman = lyr.TryGetProperty("romanization", out var r) ? r.GetString() : null;
        return (lrc, trans, roman);
    }

    public async Task<List<CommentItem>> FetchCommentsAsync(SongItem song)
    {
        var list = new List<CommentItem>();
        using var doc = await _transport.PostJsonAsync("/api/comments", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            limit = 20,
            offset = 0
        });
        if (doc is null || !doc.RootElement.TryGetProperty("items", out var arr)) return list;

        foreach (var row in arr.EnumerateArray())
        {
            var nick = row.TryGetProperty("user", out var u) && u.TryGetProperty("nickname", out var n) ? n.GetString() ?? "听友" : "听友";
            list.Add(new CommentItem
            {
                Id = row.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty,
                Nickname = nick,
                Content = row.TryGetProperty("content", out var cEl) ? cEl.GetString() ?? string.Empty : string.Empty,
                LikedCount = row.TryGetProperty("likedCount", out var lc) && lc.ValueKind == JsonValueKind.Number ? lc.GetInt32() : 0
            });
        }
        return list;
    }

    public async Task<bool> PushSyncSnapshotAsync(IEnumerable<SongItem> likedSongs)
    {
        var snapshot = new
        {
            version = 1,
            updatedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
            deviceId = "windows-native",
            likedSongs = likedSongs.Select(s => new { id = s.Id, sourceId = s.SourceId, title = s.Title, artists = s.ArtistText, durationMs = s.DurationMs }),
            playlists = Array.Empty<object>(),
            history = Array.Empty<object>(),
            preferences = new
            {
                preferredQuality = "lossless",
                alwaysHighestQuality = false,
                preferSpatialAudio = false,
                autoMixEnabled = true,
                crossfadeSeconds = 4,
                lyricsShowTranslation = true,
                lyricsShowRomanization = true,
                lyricsFilterMetadata = true,
                lyricsFontScale = 1,
                themeMode = "dark",
                volume = 0.85
            },
            pluginSources = Array.Empty<string>()
        };
        using var res = await _transport.Http.PutAsJsonAsync(_transport.BuildUrl("/api/sync"), new { snapshot });
        return res.IsSuccessStatusCode;
    }

    public async Task<List<SongItem>> PullSyncLikedSongsAsync()
    {
        var list = new List<SongItem>();
        using var doc = await _transport.GetJsonAsync("/api/sync");
        if (doc is null || !doc.RootElement.TryGetProperty("snapshot", out var snap) || snap.ValueKind != JsonValueKind.Object) return list;
        if (!snap.TryGetProperty("likedSongs", out var arr)) return list;
        foreach (var s in arr.EnumerateArray()) list.Add(BridgeHttpTransport.ParseSongElement(s, "sync"));
        return list;
    }
}
