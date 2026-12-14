// Windows 端本地插件桥接服务 HTTP 客户端：支持插件安装、模式切换、洛雪脚本、推荐搜索、音频歌词评论与跨端同步。

using System.Net.Http;
using System.Net.Http.Json;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeClient
{
    private readonly HttpClient _http;
    private string _baseUrl;

    public string BaseUrl
    {
        get => _baseUrl;
        set => _baseUrl = string.IsNullOrWhiteSpace(value) ? "http://127.0.0.1:4318" : value.Trim().TrimEnd('/');
    }

    public BridgeClient(string baseUrl = "http://127.0.0.1:4318")
    {
        _baseUrl = baseUrl.TrimEnd('/');
        _http = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
    }

    public async Task<bool> CheckHealthAsync()
    {
        try
        {
            using var res = await _http.GetAsync($"{_baseUrl}/api/health");
            return res.IsSuccessStatusCode;
        }
        catch
        {
            return false;
        }
    }

    public async Task<List<PluginSummary>> ListPluginsAsync()
    {
        var result = new List<PluginSummary>();
        using var res = await _http.GetAsync($"{_baseUrl}/api/plugins");
        if (!res.IsSuccessStatusCode) return result;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("plugins", out var arr)) return result;

        foreach (var item in arr.EnumerateArray())
        {
            var manifest = item.GetProperty("manifest");
            var nameProp = manifest.GetProperty("name");
            var name = nameProp.ValueKind == JsonValueKind.String
                ? nameProp.GetString() ?? string.Empty
                : nameProp.TryGetProperty("zh-Hans", out var zh) ? zh.GetString() ?? string.Empty : item.GetProperty("id").GetString() ?? string.Empty;

            result.Add(new PluginSummary
            {
                Id = item.GetProperty("id").GetString() ?? string.Empty,
                Name = name,
                Version = manifest.GetProperty("version").GetString() ?? "1.0.0",
                Mode = item.GetProperty("mode").GetString() ?? "enabled",
                Active = item.GetProperty("active").GetBoolean(),
                Sha256 = item.TryGetProperty("sha256", out var sha) ? sha.GetString() ?? string.Empty : string.Empty
            });
        }
        return result;
    }

    public async Task<bool> InstallPluginZipAsync(string filePath)
    {
        var bytes = await System.IO.File.ReadAllBytesAsync(filePath);
        using var content = new ByteArrayContent(bytes);
        using var res = await _http.PostAsync($"{_baseUrl}/api/plugins/install-zip", content);
        return res.IsSuccessStatusCode;
    }

    public async Task<bool> SetPluginModeAsync(string pluginId, string mode)
    {
        using var res = await _http.PatchAsJsonAsync($"{_baseUrl}/api/plugins/{Uri.EscapeDataString(pluginId)}/mode", new { mode });
        return res.IsSuccessStatusCode;
    }

    public async Task<bool> InstallLxScriptAsync(string code, string filename = "custom-lx.js")
    {
        using var res = await _http.PostAsJsonAsync($"{_baseUrl}/api/lx-sources", new { code, filename });
        return res.IsSuccessStatusCode;
    }

    public async Task<List<SongItem>> FetchRecommendAsync()
    {
        var list = new List<SongItem>();
        using var res = await _http.GetAsync($"{_baseUrl}/api/recommend");
        if (!res.IsSuccessStatusCode) return list;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("tracks", out var arr)) return list;

        foreach (var s in arr.EnumerateArray())
        {
            list.Add(ParseSongElement(s, "plugin"));
        }
        return list;
    }

    public async Task<List<SongItem>> AggregateSearchSongsAsync(string keyword)
    {
        var list = new List<SongItem>();
        using var res = await _http.PostAsJsonAsync($"{_baseUrl}/api/aggregate/search", new
        {
            keyword,
            type = "songs",
            limit = 25,
            offset = 0
        });
        if (!res.IsSuccessStatusCode) return list;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("results", out var buckets)) return list;

        foreach (var b in buckets.EnumerateArray())
        {
            var srcId = b.GetProperty("sourceId").GetString() ?? "plugin";
            if (!b.TryGetProperty("items", out var items)) continue;
            foreach (var s in items.EnumerateArray())
            {
                list.Add(ParseSongElement(s, srcId));
            }
        }
        return list;
    }

    public async Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless")
    {
        using var res = await _http.PostAsJsonAsync($"{_baseUrl}/api/playback/resolve", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            quality
        });
        if (!res.IsSuccessStatusCode) return null;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("audio", out var audio)) return null;
        var url = audio.GetProperty("url").GetString();
        if (string.IsNullOrWhiteSpace(url)) return null;
        var q = audio.TryGetProperty("quality", out var qEl) ? qEl.GetString() ?? quality : quality;
        double? br = audio.TryGetProperty("bitrate", out var bEl) && bEl.ValueKind == JsonValueKind.Number ? bEl.GetDouble() : null;
        return (url, FormatHelpers.FormatQualityLabel(q, br));
    }

    public async Task<(string? Lrc, string? Translation, string? Romanization)> ResolveLyricsAsync(SongItem song)
    {
        using var res = await _http.PostAsJsonAsync($"{_baseUrl}/api/lyrics/resolve", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            allowCommunityFallback = true
        });
        if (!res.IsSuccessStatusCode) return (null, null, null);
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("lyrics", out var lyr) || lyr.ValueKind != JsonValueKind.Object)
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
        using var res = await _http.PostAsJsonAsync($"{_baseUrl}/api/comments", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            limit = 20,
            offset = 0
        });
        if (!res.IsSuccessStatusCode) return list;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("items", out var arr)) return list;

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
        using var res = await _http.PutAsJsonAsync($"{_baseUrl}/api/sync", new { snapshot });
        return res.IsSuccessStatusCode;
    }

    public async Task<List<SongItem>> PullSyncLikedSongsAsync()
    {
        var list = new List<SongItem>();
        using var res = await _http.GetAsync($"{_baseUrl}/api/sync");
        if (!res.IsSuccessStatusCode) return list;
        using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync());
        if (!doc.RootElement.TryGetProperty("snapshot", out var snap) || snap.ValueKind != JsonValueKind.Object) return list;
        if (!snap.TryGetProperty("likedSongs", out var arr)) return list;
        foreach (var s in arr.EnumerateArray()) list.Add(ParseSongElement(s, "sync"));
        return list;
    }

    private static SongItem ParseSongElement(JsonElement s, string fallbackSource)
    {
        return new SongItem
        {
            Id = s.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty,
            SourceId = s.TryGetProperty("sourceId", out var srcEl) ? srcEl.GetString() ?? fallbackSource : fallbackSource,
            Title = s.TryGetProperty("title", out var tEl) ? tEl.GetString() ?? string.Empty : string.Empty,
            ArtistText = ExtractArtists(s),
            DurationMs = s.TryGetProperty("durationMs", out var dur) && dur.ValueKind == JsonValueKind.Number ? dur.GetInt64() : 0,
            CoverUrl = s.TryGetProperty("coverUrl", out var cov) ? cov.GetString() : null
        };
    }

    private static string ExtractArtists(JsonElement song)
    {
        if (!song.TryGetProperty("artists", out var artists)) return "未知歌手";
        if (artists.ValueKind == JsonValueKind.String) return artists.GetString() ?? "未知歌手";
        if (artists.ValueKind == JsonValueKind.Array)
        {
            var names = artists.EnumerateArray()
                .Select(a => a.TryGetProperty("name", out var n) ? n.GetString() : null)
                .Where(n => !string.IsNullOrWhiteSpace(n));
            var joined = string.Join(" / ", names);
            return string.IsNullOrEmpty(joined) ? "未知歌手" : joined;
        }
        return "未知歌手";
    }
}
