// Windows 端检查更新与热更新 HTTP 客户端：对接 Bridge /api/update/* 路由完成版本检测、带进度下载与配置热刷新。

using System.Text.Json;

namespace CodaOmni.Windows.Services;

public sealed record UpdateCheckResult(
    string Status,
    string CurrentVersion,
    string LatestVersion,
    bool HasUpdate,
    string ReleaseUrl,
    string ReleaseNotes,
    string AssetName,
    string AssetUrl,
    long AssetSize,
    string Message,
    string? Digest = null);

public sealed record UpdateDownloadStatusResult(
    string State,
    string Version,
    string AssetName,
    long DownloadedBytes,
    long TotalBytes,
    double Percent,
    string? FilePath,
    string? Sha256,
    string Message);

public sealed class BridgeUpdateClient
{
    private readonly BridgeHttpTransport _transport;

    public BridgeUpdateClient(BridgeHttpTransport transport)
    {
        _transport = transport;
    }

    public async Task<UpdateCheckResult> CheckUpdateAsync(string platform = "windows", string currentVersion = "0.1.12", bool delta = true)
    {
        var query = $"/api/update/check?platform={Uri.EscapeDataString(platform)}&currentVersion={Uri.EscapeDataString(currentVersion)}&delta={(delta ? "true" : "false")}";
        var doc = await _transport.GetJsonAsync(query);
        if (doc is null)
        {
            return new UpdateCheckResult(
                "offline", currentVersion, currentVersion, false,
                "https://github.com/Matrtex/Coda-Omni/releases", "", "", "", 0,
                "本地桥接引擎未就绪，请稍后重试或直接访问 GitHub Releases。");
        }
        using (doc)
        {
            var r = doc.RootElement;
            return new UpdateCheckResult(
                ReadStr(r, "status", "up_to_date"),
                ReadStr(r, "currentVersion", currentVersion),
                ReadStr(r, "latestVersion", currentVersion),
                r.TryGetProperty("hasUpdate", out var hu) && hu.ValueKind == JsonValueKind.True,
                ReadStr(r, "releaseUrl", "https://github.com/Matrtex/Coda-Omni/releases"),
                ReadStr(r, "releaseNotes", ""),
                ReadStr(r, "assetName", ""),
                ReadStr(r, "assetUrl", ""),
                r.TryGetProperty("assetSize", out var sz) && sz.TryGetInt64(out var lsz) ? lsz : 0,
                ReadStr(r, "message", $"当前已是最新版本 v{currentVersion}"),
                ReadStr(r, "assetSha256", "")
            );
        }
    }

    public async Task<bool> StartDownloadAsync(string url, string assetName, string version)
    {
        var doc = await _transport.PostJsonAsync("/api/update/download", new { url, assetName, version });
        if (doc is null) return false;
        using (doc)
        {
            return doc.RootElement.TryGetProperty("ok", out var okProp) && okProp.ValueKind == JsonValueKind.True;
        }
    }

    public async Task<UpdateDownloadStatusResult?> GetDownloadStatusAsync()
    {
        var doc = await _transport.GetJsonAsync("/api/update/status");
        if (doc is null) return null;
        using (doc)
        {
            var r = doc.RootElement;
            return new UpdateDownloadStatusResult(
                ReadStr(r, "state", "idle"),
                ReadStr(r, "version", "0.1.12"),
                ReadStr(r, "assetName", ""),
                r.TryGetProperty("downloadedBytes", out var db) && db.TryGetInt64(out var ldb) ? ldb : 0,
                r.TryGetProperty("totalBytes", out var tb) && tb.TryGetInt64(out var ltb) ? ltb : 0,
                r.TryGetProperty("percent", out var pc) && pc.TryGetDouble(out var dpc) ? dpc : 0.0,
                r.TryGetProperty("filePath", out var fp) && fp.ValueKind == JsonValueKind.String ? fp.GetString() : null,
                r.TryGetProperty("sha256", out var sh) && sh.ValueKind == JsonValueKind.String ? sh.GetString() : null,
                ReadStr(r, "message", "")
            );
        }
    }

    public async Task<string> HotRefreshAsync()
    {
        var doc = await _transport.PostJsonAsync("/api/update/hot-refresh", new { });
        if (doc is null) return "热刷新失败：本地桥接引擎未连接。";
        using (doc)
        {
            return ReadStr(doc.RootElement, "message", "已完成配置与音源规则热刷新");
        }
    }

    private static string ReadStr(JsonElement el, string prop, string fallback) =>
        el.TryGetProperty(prop, out var v) && v.ValueKind == JsonValueKind.String
            ? v.GetString() ?? fallback
            : fallback;
}
