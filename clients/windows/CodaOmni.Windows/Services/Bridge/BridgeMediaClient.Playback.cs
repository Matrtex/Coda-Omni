// Bridge 音频解析与单曲可用音质查询分部：支持严格原源播放与结构化不可播原因解析。

using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed partial class BridgeMediaClient
{
    private static List<TrackQualityOptionItem> ParseQualityArray(JsonElement parent, string propertyName)
    {
        var list = new List<TrackQualityOptionItem>();
        if (parent.ValueKind != JsonValueKind.Object || !parent.TryGetProperty(propertyName, out var arr)
            || arr.ValueKind != JsonValueKind.Array) return list;
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var item in arr.EnumerateArray())
        {
            if (item.ValueKind != JsonValueKind.Object) continue;
            var id = item.TryGetProperty("id", out var idEl) && idEl.ValueKind == JsonValueKind.String
                ? idEl.GetString()?.Trim() : null;
            if (string.IsNullOrWhiteSpace(id) || !seen.Add(id)) continue;
            var rawLabel = item.TryGetProperty("label", out var lEl) && lEl.ValueKind == JsonValueKind.String
                ? lEl.GetString()
                : null;
            list.Add(new TrackQualityOptionItem
            {
                Id = id,
                Label = FormatHelpers.FormatCatalogOptionLabel(id, rawLabel),
                Detail = item.TryGetProperty("detail", out var dEl) ? dEl.GetString() ?? string.Empty : string.Empty,
                Badge = item.TryGetProperty("badge", out var bEl) ? bEl.GetString() ?? string.Empty : string.Empty,
                Available = !item.TryGetProperty("available", out var avEl) || avEl.ValueKind != JsonValueKind.False,
                Selectable = !item.TryGetProperty("selectable", out var selEl) || selEl.ValueKind != JsonValueKind.False,
                RequiresVip = item.TryGetProperty("requiresVip", out var vEl) && vEl.ValueKind == JsonValueKind.True,
                Reason = item.TryGetProperty("reason", out var rEl) ? rEl.GetString() ?? string.Empty : string.Empty,
            });
        }
        return list;
    }

    public async Task<TrackQualitiesPayload> FetchTrackQualitiesAsync(SongItem song, CancellationToken ct = default) =>
        await QueryTrackQualitiesAsync(song, ct) ?? new TrackQualitiesPayload
        {
            SourceId = song.SourceId,
            SourceName = string.IsNullOrWhiteSpace(song.SourceName) ? song.SourceId : song.SourceName,
            SupportsQualitySwitch = false,
        };

    // 区分查询失败与插件明确撤回档位，刷新时只有前者可以沿用当前曲目已有的目录。
    internal async Task<TrackQualitiesPayload?> QueryTrackQualitiesAsync(SongItem song, CancellationToken ct)
    {
        try
        {
            using var doc = await _transport.PostJsonAsync("/api/playback/qualities", new
            {
                song = new
                {
                    id = song.Id,
                    sourceId = song.SourceId,
                    title = song.Title,
                    artists = song.ArtistText,
                    albumId = song.AlbumId ?? string.Empty,
                    albumName = song.AlbumName,
                    album = new { id = song.AlbumId ?? string.Empty, name = song.AlbumName },
                    durationMs = song.DurationMs,
                    data = song.ExtraData
                }
            }, ct);
            if (doc is null) return null;
            var root = doc.RootElement;
            var options = ParseQualityArray(root, "qualities");
            root.TryGetProperty("profile", out var profile);
            if (options.Count == 0) options = ParseQualityArray(profile, "qualities");
            var hasPolicy = root.TryGetProperty("supportsQualitySwitch", out var sw)
                || (profile.ValueKind == JsonValueKind.Object && profile.TryGetProperty("supportsQualitySwitch", out sw));
            var canSwitch = hasPolicy ? sw.ValueKind != JsonValueKind.False : options.Any(q => q.Available && q.Selectable);
            if (!canSwitch)
            {
                foreach (var option in options) option.Selectable = false;
            }
            return new TrackQualitiesPayload
            {
                SourceId = root.TryGetProperty("sourceId", out var sid) ? sid.GetString() ?? song.SourceId : song.SourceId,
                SourceName = root.TryGetProperty("sourceName", out var sn) && !string.IsNullOrWhiteSpace(sn.GetString())
                    ? sn.GetString()!
                    : string.IsNullOrWhiteSpace(song.SourceName) ? song.SourceId : song.SourceName,
                SupportsQualitySwitch = canSwitch,
                DefaultQuality = root.TryGetProperty("defaultQuality", out var dq) && !string.IsNullOrWhiteSpace(dq.GetString())
                    ? dq.GetString()!
                    : options.FirstOrDefault()?.Id ?? string.Empty,
                Qualities = options,
            };
        }
        catch (OperationCanceledException) when (ct.IsCancellationRequested) { throw; }
        catch { return null; }
    }

    public async Task<AudioResolveOutcome> ResolveAudioDetailedAsync(
        SongItem song,
        string quality = "lossless",
        bool allowQualityDowngrade = true,
        CancellationToken ct = default)
    {
        var (ok, doc) = await _transport.PostJsonWithStatusAsync("/api/playback/resolve", new
        {
            song = new
            {
                id = song.Id,
                sourceId = song.SourceId,
                title = song.Title,
                artists = song.ArtistText,
                albumId = song.AlbumId ?? string.Empty,
                albumName = song.AlbumName,
                album = new { id = song.AlbumId ?? string.Empty, name = song.AlbumName },
                durationMs = song.DurationMs,
                data = song.ExtraData
            },
            quality,
            allowCrossSourceFallback = false,
            allowQualityDowngrade
        }, ct);
        using (doc)
        {
            var fallbackSource = string.IsNullOrWhiteSpace(song.SourceName) ? song.SourceId : song.SourceName;
            if (doc is null)
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = "network_error",
                    Message = $"{fallbackSource} 无法连接音频解析服务",
                    SourceName = fallbackSource,
                };
            }
            var root = doc.RootElement;
            var sourceName = root.TryGetProperty("sourceName", out var snEl) && !string.IsNullOrWhiteSpace(snEl.GetString())
                ? snEl.GetString()!
                : fallbackSource;
            var qualities = ParseQualityArray(root, "availableQualities");
            var status = root.TryGetProperty("status", out var stEl)
                ? stEl.GetString() ?? (ok ? "playable" : "unavailable")
                : (ok ? "playable" : "unavailable");
            var reason = root.TryGetProperty("reason", out var rsEl) ? rsEl.GetString() ?? "unavailable" : "unavailable";
            var msg = root.TryGetProperty("message", out var mEl) && !string.IsNullOrWhiteSpace(mEl.GetString())
                ? mEl.GetString()!
                : (root.TryGetProperty("error", out var eEl) && !string.IsNullOrWhiteSpace(eEl.GetString())
                    ? eEl.GetString()!
                    : $"{sourceName} 暂无法播放该曲目");

            if (!ok || !root.TryGetProperty("audio", out var audio) || audio.ValueKind != JsonValueKind.Object)
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = reason,
                    Message = msg,
                    SourceName = sourceName,
                    AvailableQualities = qualities,
                };
            }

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
            if (string.IsNullOrWhiteSpace(url))
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = "unavailable",
                    Message = msg,
                    SourceName = sourceName,
                    AvailableQualities = qualities,
                };
            }
            var q = audio.TryGetProperty("quality", out var qEl) && qEl.ValueKind == JsonValueKind.String
                ? qEl.GetString()?.Trim() ?? string.Empty : string.Empty;
            var actualQ = audio.TryGetProperty("actualQuality", out var aqEl) && aqEl.ValueKind == JsonValueKind.String
                ? aqEl.GetString()?.Trim() ?? string.Empty
                : (audio.TryGetProperty("actual_quality", out var aq2El) && aq2El.ValueKind == JsonValueKind.String
                    ? aq2El.GetString()?.Trim() ?? string.Empty : string.Empty);
            double? br = audio.TryGetProperty("bitrate", out var bEl) && bEl.ValueKind == JsonValueKind.Number ? bEl.GetDouble() : null;
            var isTrial = status == "trial_only"
                || (audio.TryGetProperty("isTrial", out var tEl) && tEl.ValueKind == JsonValueKind.True)
                || (audio.TryGetProperty("trial", out var t2El) && t2El.ValueKind == JsonValueKind.True)
                || (audio.TryGetProperty("isPreview", out var t3El) && t3El.ValueKind == JsonValueKind.True);
            var baseLabel = FormatHelpers.ResolveDisplayQualityLabel(q, actualQ, isTrial: false, br, qualities);
            // 手动切换要求平台确认目标档位，不让试听片段或自动降档的结果替换原流。
            if (!allowQualityDowngrade && (isTrial || !string.Equals(q, quality, StringComparison.Ordinal)))
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = isTrial ? "trial_only" : "quality_unsupported",
                    Message = isTrial ? $"{sourceName} 仅返回试听片段" : $"{sourceName} 未提供所选音质，实际返回 {baseLabel}",
                    SourceName = sourceName,
                    AvailableQualities = qualities,
                };
            }
            var label = FormatHelpers.ResolveDisplayQualityLabel(q, actualQ, isTrial, br, qualities, sourceName);
            return new AudioResolveOutcome
            {
                Status = isTrial ? "trial_only" : "playable",
                Url = url,
                QualityId = q,
                ActualQualityId = actualQ,
                QualityLabel = label,
                IsTrial = isTrial,
                Reason = isTrial ? "trial_only" : string.Empty,
                Message = isTrial ? msg : string.Empty,
                SourceName = sourceName,
                AvailableQualities = qualities,
            };
        }
    }

    public async Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless", CancellationToken ct = default)
    {
        var outcome = await ResolveAudioDetailedAsync(song, quality, allowQualityDowngrade: true, ct);
        return outcome.IsPlayable ? (outcome.Url!, outcome.QualityLabel) : null;
    }
}
