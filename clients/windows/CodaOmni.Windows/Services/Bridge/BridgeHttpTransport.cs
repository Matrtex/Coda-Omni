// Bridge HTTP 共享传输层：统一管理 BaseUrl、HttpClient、JSON 错误提取与歌曲对象反序列化。

using System.Net;
using System.Net.Http;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeHttpTransport
{
    private string _baseUrl;

    public HttpClient Http { get; }

    public string BaseUrl
    {
        get => _baseUrl;
        set
        {
            _baseUrl = string.IsNullOrWhiteSpace(value) ? "http://127.0.0.1:4318" : value.Trim().TrimEnd('/');
            ArtworkImageHelper.BridgeBaseUrl = _baseUrl;
        }
    }

    public BridgeHttpTransport(string baseUrl = "http://127.0.0.1:4318")
    {
        _baseUrl = baseUrl.TrimEnd('/');
        ArtworkImageHelper.BridgeBaseUrl = _baseUrl;
        var handler = new SocketsHttpHandler
        {
            PooledConnectionLifetime = TimeSpan.FromMinutes(5),
            PooledConnectionIdleTimeout = TimeSpan.FromMinutes(2),
            MaxConnectionsPerServer = 16,
            AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate | DecompressionMethods.Brotli,
        };
        Http = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(15) };
    }

    public string BuildUrl(string relativePath) => $"{_baseUrl}{relativePath}";

    public async Task<bool> CheckHealthAsync()
    {
        try
        {
            using var res = await Http.GetAsync(BuildUrl("/api/health"));
            return res.IsSuccessStatusCode;
        }
        catch
        {
            return false;
        }
    }

    public async Task<JsonDocument?> GetJsonAsync(string relativePath, CancellationToken ct = default)
    {
        using var res = await Http.GetAsync(BuildUrl(relativePath), ct);
        if (!res.IsSuccessStatusCode) return null;
        return JsonDocument.Parse(await res.Content.ReadAsStringAsync(ct));
    }

    public async Task<JsonDocument?> PostJsonAsync(string relativePath, object payload, CancellationToken ct = default)
    {
        using var res = await Http.PostAsJsonAsync(BuildUrl(relativePath), payload, ct);
        if (!res.IsSuccessStatusCode) return null;
        return JsonDocument.Parse(await res.Content.ReadAsStringAsync(ct));
    }

    public async Task<(bool Ok, JsonDocument? Doc)> PostJsonWithStatusAsync(string relativePath, object payload, CancellationToken ct = default)
    {
        using var res = await Http.PostAsJsonAsync(BuildUrl(relativePath), payload, ct);
        var text = await res.Content.ReadAsStringAsync(ct);
        JsonDocument? doc = null;
        if (!string.IsNullOrWhiteSpace(text))
        {
            try { doc = JsonDocument.Parse(text); } catch { /* 忽略非 JSON 错误体 */ }
        }
        return (res.IsSuccessStatusCode, doc);
    }

    public async Task<JsonDocument?> PatchJsonAsync(string relativePath, object payload)
    {
        using var res = await Http.PatchAsJsonAsync(BuildUrl(relativePath), payload);
        if (!res.IsSuccessStatusCode) return null;
        return JsonDocument.Parse(await res.Content.ReadAsStringAsync());
    }

    public async Task<string> PostJsonStrictAsync(string relativePath, object payload)
    {
        var json = JsonSerializer.Serialize(payload);
        using var resp = await Http.PostAsync(
            BuildUrl(relativePath),
            new StringContent(json, Encoding.UTF8, "application/json")
        );
        var text = await resp.Content.ReadAsStringAsync();
        if (!resp.IsSuccessStatusCode) throw new InvalidOperationException(ExtractError(text));
        return text;
    }

    public async Task<string> PutJsonStrictAsync(string relativePath, object payload)
    {
        var json = JsonSerializer.Serialize(payload);
        using var resp = await Http.PutAsync(
            BuildUrl(relativePath),
            new StringContent(json, Encoding.UTF8, "application/json")
        );
        var text = await resp.Content.ReadAsStringAsync();
        if (!resp.IsSuccessStatusCode) throw new InvalidOperationException(ExtractError(text));
        return text;
    }

    public static string ExtractError(string raw)
    {
        try
        {
            using var doc = JsonDocument.Parse(raw);
            if (doc.RootElement.TryGetProperty("error", out var err)) return err.GetString() ?? "请求失败";
        }
        catch
        {
            // 忽略非 JSON 错误体
        }
        return string.IsNullOrWhiteSpace(raw) ? "请求失败" : raw;
    }

    public static SongItem ParseSongElement(JsonElement s, string fallbackSource)
    {
        var sourceId = s.TryGetProperty("sourceId", out var srcEl)
            ? srcEl.GetString() ?? fallbackSource
            : fallbackSource;
        var sourceName = s.TryGetProperty("sourceName", out var snEl)
            ? snEl.GetString() ?? string.Empty
            : string.Empty;
        var albumName = ExtractAlbumName(s);
        JsonElement? extraData = s.TryGetProperty("data", out var dataEl) && dataEl.ValueKind != JsonValueKind.Null
            ? dataEl.Clone()
            : null;

        var eyebrow = s.TryGetProperty("eyebrowLabel", out var ebEl) && ebEl.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(ebEl.GetString())
            ? ebEl.GetString()!
            : (string.IsNullOrWhiteSpace(sourceName) ? "每日精选" : $"{sourceName} · 精选");

        return new SongItem
        {
            Id = s.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty,
            SourceId = sourceId,
            SourceName = sourceName,
            Title = s.TryGetProperty("title", out var tEl) ? tEl.GetString() ?? string.Empty : string.Empty,
            ArtistText = ExtractArtists(s),
            ArtistId = ExtractArtistId(s),
            AlbumName = albumName,
            AlbumId = ExtractAlbumId(s),
            DurationMs = s.TryGetProperty("durationMs", out var dur) && dur.ValueKind == JsonValueKind.Number ? dur.GetInt64() : 0,
            CoverUrl = s.TryGetProperty("coverUrl", out var cov) ? cov.GetString() : null,
            ExtraData = extraData,
            EyebrowLabel = eyebrow
        };
    }

    private static string? ExtractArtistId(JsonElement song)
    {
        if (song.TryGetProperty("artistId", out var aid) && aid.ValueKind == JsonValueKind.String)
        {
            var v = aid.GetString();
            if (!string.IsNullOrWhiteSpace(v)) return v;
        }
        if (song.TryGetProperty("artists", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var a in arr.EnumerateArray())
            {
                if (a.ValueKind == JsonValueKind.Object && a.TryGetProperty("id", out var idEl))
                {
                    var v = idEl.ValueKind == JsonValueKind.Number ? idEl.GetInt64().ToString() : idEl.GetString();
                    if (!string.IsNullOrWhiteSpace(v)) return v;
                }
            }
        }
        return null;
    }

    private static string? ExtractAlbumId(JsonElement song)
    {
        if (song.TryGetProperty("albumId", out var aid))
        {
            var v = aid.ValueKind == JsonValueKind.Number
                ? (aid.TryGetInt64(out var n) ? n.ToString() : aid.GetRawText())
                : aid.ValueKind == JsonValueKind.String ? aid.GetString() : null;
            if (!string.IsNullOrWhiteSpace(v)) return v;
        }
        if (song.TryGetProperty("album", out var al) && al.ValueKind == JsonValueKind.Object && al.TryGetProperty("id", out var idEl))
        {
            var v = idEl.ValueKind == JsonValueKind.Number
                ? (idEl.TryGetInt64(out var n) ? n.ToString() : idEl.GetRawText())
                : idEl.GetString();
            if (!string.IsNullOrWhiteSpace(v)) return v;
        }
        return null;
    }

    private static string ExtractAlbumName(JsonElement song)
    {
        if (song.TryGetProperty("albumName", out var an) && an.ValueKind == JsonValueKind.String)
        {
            var txt = an.GetString();
            if (!string.IsNullOrWhiteSpace(txt)) return txt;
        }
        if (song.TryGetProperty("album", out var al))
        {
            if (al.ValueKind == JsonValueKind.String) return al.GetString() ?? string.Empty;
            if (al.ValueKind == JsonValueKind.Object && al.TryGetProperty("name", out var n))
            {
                return n.GetString() ?? string.Empty;
            }
        }
        return string.Empty;
    }

    private static string ExtractArtists(JsonElement song)
    {
        if (!song.TryGetProperty("artists", out var artists)) return "未知歌手";
        if (artists.ValueKind == JsonValueKind.String) return artists.GetString() ?? "未知歌手";
        if (artists.ValueKind == JsonValueKind.Array)
        {
            var names = new List<string>();
            foreach (var a in artists.EnumerateArray())
            {
                if (a.ValueKind == JsonValueKind.String)
                {
                    var s = a.GetString();
                    if (!string.IsNullOrWhiteSpace(s)) names.Add(s);
                }
                else if (a.TryGetProperty("name", out var n))
                {
                    var s = n.GetString();
                    if (!string.IsNullOrWhiteSpace(s)) names.Add(s);
                }
            }
            return names.Count > 0 ? string.Join(" / ", names) : "未知歌手";
        }
        return "未知歌手";
    }
}
