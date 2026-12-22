// Bridge 媒体能力客户端：聚合推荐、搜索、音频流解析、歌词、评论与跨端快照同步。

using System.IO;
using System.Net.Http;
using System.Net.Http.Json;
using System.Text;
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
        var bundle = await FetchRecommendBundleAsync(pluginId);
        return bundle.Tracks;
    }

    /// 按平台拉取实时公开热门搜索词（服务端自动随机洗牌返回）。
    public async Task<List<string>> FetchHotSearchKeywordsAsync(string? sourceId = null)
    {
        var list = new List<string>();
        var sid = string.IsNullOrWhiteSpace(sourceId) ? "aggregate" : sourceId.Trim();
        using var doc = await _transport.GetJsonAsync($"/api/search/hot?sourceId={Uri.EscapeDataString(sid)}");
        if (doc is null || !doc.RootElement.TryGetProperty("keywords", out var arr) || arr.ValueKind != JsonValueKind.Array)
        {
            return list;
        }
        foreach (var item in arr.EnumerateArray())
        {
            if (item.ValueKind == JsonValueKind.String)
            {
                var kw = item.GetString()?.Trim();
                if (!string.IsNullOrWhiteSpace(kw)) list.Add(kw);
            }
        }
        return list;
    }

    public async Task<(List<SongItem> Tracks, List<UserPlaylistItem> Playlists, List<AlbumItem> Albums)> FetchRecommendBundleAsync(
        string? pluginId = null)
    {
        var tracks = new List<SongItem>();
        var playlists = new List<UserPlaylistItem>();
        var albums = new List<AlbumItem>();
        var path = string.IsNullOrWhiteSpace(pluginId)
            ? "/api/recommend"
            : $"/api/recommend?pluginId={Uri.EscapeDataString(pluginId)}";
        using var doc = await _transport.GetJsonAsync(path);
        if (doc is null) return (tracks, playlists, albums);

        if (doc.RootElement.TryGetProperty("tracks", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var s in arr.EnumerateArray())
            {
                tracks.Add(BridgeHttpTransport.ParseSongElement(s, "plugin"));
            }
        }

        if (doc.RootElement.TryGetProperty("playlists", out var plArr) && plArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var p in plArr.EnumerateArray())
            {
                var id = p.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                var name = p.TryGetProperty("name", out var nEl) ? nEl.GetString()
                    : (p.TryGetProperty("title", out var tEl) ? tEl.GetString() : string.Empty);
                if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                var srcId = p.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? "plugin" : "plugin";
                var srcName = p.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? srcId : srcId;
                var cover = p.TryGetProperty("coverUrl", out var cEl) ? cEl.GetString() : null;
                var copywriter = p.TryGetProperty("copywriter", out var cwEl) ? cwEl.GetString() ?? string.Empty : string.Empty;
                var playCount = p.TryGetProperty("playCount", out var pcEl) && pcEl.ValueKind == JsonValueKind.Number
                    ? (long)pcEl.GetDouble()
                    : 0;
                var trackCount = p.TryGetProperty("trackCount", out var tcEl) && tcEl.ValueKind == JsonValueKind.Number
                    ? tcEl.GetInt32()
                    : 0;
                var personalized = p.TryGetProperty("isPersonalized", out var ipEl) && ipEl.ValueKind == JsonValueKind.True;
                playlists.Add(new UserPlaylistItem
                {
                    Id = id,
                    SourceId = srcId,
                    SourceName = srcName,
                    Name = name,
                    CoverUrl = string.IsNullOrWhiteSpace(cover) ? null : cover,
                    Copywriter = copywriter,
                    PlayCount = playCount,
                    TrackCount = trackCount,
                    IsCloud = true,
                    IsPersonalized = personalized,
                });
            }
        }

        if (doc.RootElement.TryGetProperty("albums", out var alArr) && alArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var a in alArr.EnumerateArray())
            {
                var id = a.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                var name = a.TryGetProperty("name", out var nEl) ? nEl.GetString() ?? string.Empty : string.Empty;
                if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                var srcId = a.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? "plugin" : "plugin";
                var srcName = a.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? srcId : srcId;
                albums.Add(new AlbumItem
                {
                    Id = id,
                    SourceId = srcId,
                    SourceName = srcName,
                    Name = name,
                    ArtistId = a.TryGetProperty("artistId", out var aidEl) ? aidEl.GetString() : null,
                    ArtistName = a.TryGetProperty("artistName", out var anEl) ? anEl.GetString() ?? "未知歌手" : "未知歌手",
                    CoverUrl = a.TryGetProperty("coverUrl", out var cEl) ? cEl.GetString() : null,
                    PublishDate = a.TryGetProperty("publishDate", out var pdEl) ? pdEl.GetString() ?? string.Empty : string.Empty,
                    TrackCount = a.TryGetProperty("trackCount", out var tcEl) && tcEl.ValueKind == JsonValueKind.Number ? tcEl.GetInt32() : 0,
                });
            }
        }

        return (tracks, playlists, albums);
    }

    /// NDJSON 流式并发搜索：各平台在 Rust 桥接内并行检索并谁先回来立刻回调渲染，彻底消除切平台长等待与阻塞卡顿。
    public async Task<bool> StreamAggregateSearchBundleAsync(
        string keyword,
        string? sourceId,
        Action<string, List<SongItem>, List<ArtistItem>, List<AlbumItem>> onSourceBucket,
        CancellationToken ct = default)
    {
        object payload = string.IsNullOrWhiteSpace(sourceId) || string.Equals(sourceId, "aggregate", StringComparison.OrdinalIgnoreCase)
            ? new { keyword, songLimit = 25, artistLimit = 14, albumLimit = 15, offset = 0 }
            : new { keyword, sourceIds = new[] { sourceId }, songLimit = 25, artistLimit = 14, albumLimit = 15, offset = 0 };

        using var req = new HttpRequestMessage(HttpMethod.Post, _transport.BuildUrl("/api/aggregate/search/stream"))
        {
            Content = new StringContent(JsonSerializer.Serialize(payload), Encoding.UTF8, "application/json")
        };
        using var res = await _transport.Http.SendAsync(req, HttpCompletionOption.ResponseHeadersRead, ct);
        if (!res.IsSuccessStatusCode) return false;

        await using var stream = await res.Content.ReadAsStreamAsync(ct);
        using var reader = new StreamReader(stream, Encoding.UTF8);
        while (!ct.IsCancellationRequested)
        {
            var line = await reader.ReadLineAsync(ct);
            if (line is null) break;
            if (string.IsNullOrWhiteSpace(line)) continue;
            try
            {
                using var doc = JsonDocument.Parse(line);
                var root = doc.RootElement;
                var srcId = root.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? "plugin" : "plugin";
                var srcName = root.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? string.Empty : string.Empty;

                var songs = new List<SongItem>();
                if (root.TryGetProperty("songs", out var sArr) && sArr.ValueKind == JsonValueKind.Array)
                {
                    foreach (var s in sArr.EnumerateArray()) songs.Add(BridgeHttpTransport.ParseSongElement(s, srcId));
                }
                var artists = new List<ArtistItem>();
                if (root.TryGetProperty("artists", out var arArr) && arArr.ValueKind == JsonValueKind.Array)
                {
                    foreach (var a in arArr.EnumerateArray())
                    {
                        var item = ParseArtistElement(a, srcId, srcName);
                        if (!string.IsNullOrWhiteSpace(item.Name)) artists.Add(item);
                    }
                }
                var albums = new List<AlbumItem>();
                if (root.TryGetProperty("albums", out var alArr) && alArr.ValueKind == JsonValueKind.Array)
                {
                    foreach (var al in alArr.EnumerateArray())
                    {
                        var item = ParseAlbumElement(al, srcId, srcName);
                        if (!string.IsNullOrWhiteSpace(item.Name)) albums.Add(item);
                    }
                }
                onSourceBucket(srcId, songs, artists, albums);
            }
            catch
            {
                // 跳过单行格式异常，保证其余平台流式结果不中断
            }
        }
        return true;
    }

    public async Task<List<SongItem>> AggregateSearchSongsAsync(string keyword, string? sourceId = null)
    {
        var list = new List<SongItem>();
        object payload = string.IsNullOrWhiteSpace(sourceId) || sourceId == "aggregate"
            ? new { keyword, type = "songs", limit = 25, offset = 0 }
            : new { keyword, type = "songs", sourceIds = new[] { sourceId }, limit = 25, offset = 0 };
        using var doc = await _transport.PostJsonAsync("/api/aggregate/search", payload);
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
            song = new
            {
                id = song.Id,
                sourceId = song.SourceId,
                title = song.Title,
                artists = song.ArtistText,
                durationMs = song.DurationMs,
                data = song.ExtraData
            },
            quality
        });
        if (doc is null || !doc.RootElement.TryGetProperty("audio", out var audio)) return null;
        var proxied = audio.TryGetProperty("proxiedUrl", out var pEl) ? pEl.GetString() : null;
        var rawUrl = audio.TryGetProperty("url", out var uEl) ? uEl.GetString() : null;
        // 统一优先经本机 Rust HTTP 音频代理播放（避免 Windows 10 Win32 MediaPlayer 直连现代 HTTPS CDN 出现 0:00 卡死）
        string? url;
        if (!string.IsNullOrWhiteSpace(proxied))
        {
            url = proxied.StartsWith("http", StringComparison.OrdinalIgnoreCase)
                ? proxied
                : _transport.BuildUrl(proxied);
        }
        else if (!string.IsNullOrWhiteSpace(rawUrl) && rawUrl.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
        {
            url = _transport.BuildUrl($"/api/proxy/audio?url={Uri.EscapeDataString(rawUrl)}");
        }
        else
        {
            url = rawUrl;
        }
        if (string.IsNullOrWhiteSpace(url)) return null;
        var q = audio.TryGetProperty("quality", out var qEl) ? qEl.GetString() ?? quality : quality;
        double? br = audio.TryGetProperty("bitrate", out var bEl) && bEl.ValueKind == JsonValueKind.Number ? bEl.GetDouble() : null;
        var isTrial = audio.TryGetProperty("isTrial", out var tEl) && tEl.ValueKind == JsonValueKind.True;
        var label = isTrial ? "试听片段 · 30s" : FormatHelpers.FormatQualityLabel(q, br);
        return (url, label);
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

    public async Task<List<CommentItem>> FetchCommentsAsync(SongItem song, string sort = "hot")
    {
        var (items, _) = await FetchCommentsWithTotalAsync(song, sort);
        return items;
    }

    public async Task<(List<CommentItem> Items, long Total)> FetchCommentsWithTotalAsync(SongItem song, string sort = "hot")
    {
        var list = new List<CommentItem>();
        long total = 0;
        using var doc = await _transport.PostJsonAsync("/api/comments", new
        {
            song = new { id = song.Id, sourceId = song.SourceId, title = song.Title, artists = song.ArtistText, durationMs = song.DurationMs },
            sort,
            limit = 25,
            offset = 0
        });
        if (doc is null || !doc.RootElement.TryGetProperty("items", out var arr)) return (list, 0);
        if (doc.RootElement.TryGetProperty("total", out var totEl) && totEl.ValueKind == JsonValueKind.Number)
        {
            total = (long)totEl.GetDouble();
        }

        foreach (var row in arr.EnumerateArray())
        {
            var hasUser = row.TryGetProperty("user", out var u) && u.ValueKind == JsonValueKind.Object;
            var nick = hasUser && u.TryGetProperty("nickname", out var n) ? n.GetString() ?? "听友" : "听友";
            var avatar = hasUser && u.TryGetProperty("avatarUrl", out var av) ? av.GetString() : null;
            var timeStr = row.TryGetProperty("timeStr", out var ts) ? ts.GetString() ?? string.Empty : string.Empty;
            if (string.IsNullOrWhiteSpace(timeStr) && row.TryGetProperty("time", out var tEl) && tEl.ValueKind == JsonValueKind.Number)
            {
                var ms = tEl.GetInt64();
                if (ms > 0)
                {
                    var dt = DateTimeOffset.FromUnixTimeMilliseconds(ms).ToLocalTime();
                    timeStr = $"{dt.Year}年{dt.Month}月{dt.Day}日";
                }
            }
            list.Add(new CommentItem
            {
                Id = row.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty,
                Nickname = nick,
                AvatarUrl = string.IsNullOrWhiteSpace(avatar) ? null : avatar,
                TimeLabel = timeStr,
                Content = row.TryGetProperty("content", out var cEl) ? cEl.GetString() ?? string.Empty : string.Empty,
                LikedCount = row.TryGetProperty("likedCount", out var lc) && lc.ValueKind == JsonValueKind.Number ? lc.GetInt32() : 0
            });
        }
        return (list, Math.Max(total, list.Count));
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

    public async Task<List<ArtistItem>> AggregateSearchArtistsAsync(string keyword, string? sourceId = null)
    {
        var list = new List<ArtistItem>();
        object payload = string.IsNullOrWhiteSpace(sourceId) || sourceId == "aggregate"
            ? new { keyword, type = "artists", limit = 14, offset = 0 }
            : new { keyword, type = "artists", sourceIds = new[] { sourceId }, limit = 14, offset = 0 };
        using var doc = await _transport.PostJsonAsync("/api/aggregate/search", payload);
        if (doc is null || !doc.RootElement.TryGetProperty("results", out var buckets)) return list;

        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var b in buckets.EnumerateArray())
        {
            var srcId = b.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? "plugin" : "plugin";
            var srcName = b.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? string.Empty : string.Empty;
            if (!b.TryGetProperty("items", out var items) || items.ValueKind != JsonValueKind.Array) continue;
            foreach (var row in items.EnumerateArray())
            {
                var artist = ParseArtistElement(row, srcId, srcName);
                if (!string.IsNullOrWhiteSpace(artist.Name) && seen.Add($"{artist.SourceId}:{artist.Id}:{artist.Name}"))
                {
                    list.Add(artist);
                }
            }
        }
        return list;
    }

    public async Task<List<AlbumItem>> AggregateSearchAlbumsAsync(string keyword, string? sourceId = null)
    {
        var list = new List<AlbumItem>();
        object payload = string.IsNullOrWhiteSpace(sourceId) || sourceId == "aggregate"
            ? new { keyword, type = "albums", limit = 15, offset = 0 }
            : new { keyword, type = "albums", sourceIds = new[] { sourceId }, limit = 15, offset = 0 };
        using var doc = await _transport.PostJsonAsync("/api/aggregate/search", payload);
        if (doc is null || !doc.RootElement.TryGetProperty("results", out var buckets)) return list;

        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var b in buckets.EnumerateArray())
        {
            var srcId = b.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? "plugin" : "plugin";
            var srcName = b.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? string.Empty : string.Empty;
            if (!b.TryGetProperty("items", out var items) || items.ValueKind != JsonValueKind.Array) continue;
            foreach (var row in items.EnumerateArray())
            {
                var album = ParseAlbumElement(row, srcId, srcName);
                if (!string.IsNullOrWhiteSpace(album.Name) && seen.Add($"{album.SourceId}:{album.Id}"))
                {
                    list.Add(album);
                }
            }
        }
        return list;
    }

    public async Task<(ArtistItem Artist, List<SongItem> HotSongs, List<AlbumItem> Albums)?> FetchArtistDetailAsync(
        string sourceId,
        string artistId,
        string? fallbackName = null)
    {
        using var doc = await _transport.PostJsonAsync("/api/detail", new
        {
            sourceId = sourceId ?? string.Empty,
            kind = "artist",
            id = artistId ?? string.Empty,
            name = fallbackName ?? string.Empty,
        });
        if (doc is null || !doc.RootElement.TryGetProperty("detail", out var detail) || detail.ValueKind != JsonValueKind.Object)
        {
            return null;
        }
        var src = detail.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? sourceId ?? string.Empty : sourceId ?? string.Empty;
        var srcName = detail.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? string.Empty : string.Empty;
        var artist = ParseArtistElement(detail, src, srcName);
        if (string.IsNullOrWhiteSpace(artist.Name) && !string.IsNullOrWhiteSpace(fallbackName))
        {
            artist.Name = fallbackName;
        }

        var hotSongs = new List<SongItem>();
        if (detail.TryGetProperty("hotSongs", out var hsArr) && hsArr.ValueKind == JsonValueKind.Array ||
            detail.TryGetProperty("songs", out hsArr) && hsArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in hsArr.EnumerateArray())
            {
                hotSongs.Add(BridgeHttpTransport.ParseSongElement(el, src));
            }
        }

        var albums = new List<AlbumItem>();
        if (detail.TryGetProperty("albums", out var alArr) && alArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in alArr.EnumerateArray())
            {
                albums.Add(ParseAlbumElement(el, src, srcName));
            }
        }
        return (artist, hotSongs, albums);
    }

    public async Task<(AlbumItem Album, List<SongItem> Tracks)?> FetchAlbumDetailAsync(
        string sourceId,
        string albumId,
        string? fallbackName = null,
        string? fallbackArtist = null)
    {
        using var doc = await _transport.PostJsonAsync("/api/detail", new
        {
            sourceId = sourceId ?? string.Empty,
            kind = "album",
            id = albumId ?? string.Empty,
            name = fallbackName ?? string.Empty,
            artist = fallbackArtist ?? string.Empty,
        });
        if (doc is null || !doc.RootElement.TryGetProperty("detail", out var detail) || detail.ValueKind != JsonValueKind.Object)
        {
            return null;
        }
        var src = detail.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() ?? sourceId ?? string.Empty : sourceId ?? string.Empty;
        var srcName = detail.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? string.Empty : string.Empty;
        var album = ParseAlbumElement(detail, src, srcName);
        if (string.IsNullOrWhiteSpace(album.Name) && !string.IsNullOrWhiteSpace(fallbackName))
        {
            album.Name = fallbackName;
        }

        var tracks = new List<SongItem>();
        if (detail.TryGetProperty("songs", out var sArr) && sArr.ValueKind == JsonValueKind.Array ||
            detail.TryGetProperty("tracks", out sArr) && sArr.ValueKind == JsonValueKind.Array)
        {
            var idx = 1;
            foreach (var el in sArr.EnumerateArray())
            {
                var song = BridgeHttpTransport.ParseSongElement(el, src);
                song.TrackIndexLabel = idx.ToString("D2");
                if (string.IsNullOrWhiteSpace(song.CoverUrl)) song.CoverUrl = album.CoverUrl;
                if (string.IsNullOrWhiteSpace(song.AlbumName)) song.AlbumName = album.Name;
                if (string.IsNullOrWhiteSpace(song.AlbumId)) song.AlbumId = album.Id;
                tracks.Add(song);
                idx++;
            }
        }
        if (album.TrackCount <= 0) album.TrackCount = tracks.Count;
        return (album, tracks);
    }

    private static ArtistItem ParseArtistElement(JsonElement el, string fallbackSource, string fallbackSourceName)
    {
        var aliases = new List<string>();
        if (el.TryGetProperty("aliases", out var aArr) && aArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var x in aArr.EnumerateArray())
            {
                var s = x.GetString();
                if (!string.IsNullOrWhiteSpace(s)) aliases.Add(s);
            }
        }
        var avatar = el.TryGetProperty("avatarUrl", out var av) && av.ValueKind == JsonValueKind.String
            ? av.GetString()
            : (el.TryGetProperty("coverUrl", out var cv) && cv.ValueKind == JsonValueKind.String ? cv.GetString() : null);
        return new ArtistItem
        {
            Id = el.TryGetProperty("id", out var idEl) ? (idEl.ValueKind == JsonValueKind.Number ? idEl.GetInt64().ToString() : idEl.GetString() ?? string.Empty) : string.Empty,
            SourceId = el.TryGetProperty("sourceId", out var srcEl) ? srcEl.GetString() ?? fallbackSource : fallbackSource,
            SourceName = el.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? fallbackSourceName : fallbackSourceName,
            Name = el.TryGetProperty("name", out var nEl) ? nEl.GetString() ?? string.Empty : string.Empty,
            Aliases = aliases,
            AvatarUrl = string.IsNullOrWhiteSpace(avatar) ? null : avatar,
            MusicSize = el.TryGetProperty("musicSize", out var ms) && ms.ValueKind == JsonValueKind.Number ? ms.GetInt32() : 0,
            AlbumSize = el.TryGetProperty("albumSize", out var als) && als.ValueKind == JsonValueKind.Number ? als.GetInt32() : 0,
            BriefDesc = el.TryGetProperty("briefDesc", out var bd) && bd.ValueKind == JsonValueKind.String ? bd.GetString() ?? string.Empty : string.Empty,
        };
    }

    private static AlbumItem ParseAlbumElement(JsonElement el, string fallbackSource, string fallbackSourceName)
    {
        var name = el.TryGetProperty("name", out var nEl) && nEl.ValueKind == JsonValueKind.String
            ? nEl.GetString() ?? string.Empty
            : (el.TryGetProperty("title", out var tEl) && tEl.ValueKind == JsonValueKind.String ? tEl.GetString() ?? string.Empty : string.Empty);
        var artistName = el.TryGetProperty("artistName", out var anEl) && anEl.ValueKind == JsonValueKind.String
            ? anEl.GetString() ?? string.Empty
            : string.Empty;
        if (string.IsNullOrWhiteSpace(artistName) && el.TryGetProperty("artists", out var aArr) && aArr.ValueKind == JsonValueKind.Array)
        {
            var first = aArr.EnumerateArray().FirstOrDefault();
            if (first.ValueKind == JsonValueKind.String) artistName = first.GetString() ?? string.Empty;
            else if (first.ValueKind == JsonValueKind.Object && first.TryGetProperty("name", out var fn)) artistName = fn.GetString() ?? string.Empty;
        }
        return new AlbumItem
        {
            Id = el.TryGetProperty("id", out var idEl) ? (idEl.ValueKind == JsonValueKind.Number ? idEl.GetInt64().ToString() : idEl.GetString() ?? string.Empty) : string.Empty,
            SourceId = el.TryGetProperty("sourceId", out var srcEl) ? srcEl.GetString() ?? fallbackSource : fallbackSource,
            SourceName = el.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? fallbackSourceName : fallbackSourceName,
            Name = name,
            ArtistId = el.TryGetProperty("artistId", out var aidEl) && aidEl.ValueKind == JsonValueKind.String ? aidEl.GetString() : null,
            ArtistName = string.IsNullOrWhiteSpace(artistName) ? "未知歌手" : artistName,
            CoverUrl = el.TryGetProperty("coverUrl", out var cv) && cv.ValueKind == JsonValueKind.String && !string.IsNullOrWhiteSpace(cv.GetString()) ? cv.GetString() : null,
            PublishDate = el.TryGetProperty("publishDate", out var pd) && pd.ValueKind == JsonValueKind.String ? pd.GetString() ?? string.Empty : string.Empty,
            Company = el.TryGetProperty("company", out var cp) && cp.ValueKind == JsonValueKind.String ? cp.GetString() ?? string.Empty : string.Empty,
            Description = el.TryGetProperty("description", out var ds) && ds.ValueKind == JsonValueKind.String ? ds.GetString() ?? string.Empty : string.Empty,
            TrackCount = el.TryGetProperty("trackCount", out var tc) && tc.ValueKind == JsonValueKind.Number ? tc.GetInt32() : 0,
        };
    }
}
