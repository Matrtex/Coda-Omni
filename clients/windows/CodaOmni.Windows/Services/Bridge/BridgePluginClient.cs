// Bridge 插件、洛雪脚本与插件中心目录管理客户端（支持按需点击下载、更新与卸载）。

using System.IO;
using System.Net.Http;
using System.Net.Http.Json;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgePluginClient
{
    private readonly BridgeHttpTransport _transport;

    public BridgePluginClient(BridgeHttpTransport transport)
    {
        _transport = transport;
    }

    public async Task<List<PluginSummary>> ListPluginsAsync()
    {
        var result = new List<PluginSummary>();
        using var doc = await _transport.GetJsonAsync("/api/plugins");
        if (doc is null || !doc.RootElement.TryGetProperty("plugins", out var arr))
            throw new InvalidOperationException("无法读取已安装插件清单");

        foreach (var item in arr.EnumerateArray())
        {
            var id = item.GetProperty("id").GetString();
            if (string.IsNullOrWhiteSpace(id) || !item.TryGetProperty("manifest", out var manifest)
                || manifest.ValueKind != JsonValueKind.Object) continue;
            manifest.TryGetProperty("name", out var name);
            if (name.ValueKind == JsonValueKind.Object && name.TryGetProperty("zh-Hans", out var zh)) name = zh;

            result.Add(new PluginSummary
            {
                Id = id,
                Name = name.ValueKind == JsonValueKind.String ? name.GetString() ?? id : id,
                Version = manifest.TryGetProperty("version", out var version) ? version.GetString() ?? "" : "",
                Mode = item.TryGetProperty("mode", out var mode) ? mode.GetString() ?? "enabled" : "enabled",
                Active = item.TryGetProperty("active", out var active) && active.ValueKind == JsonValueKind.True,
                Sha256 = item.TryGetProperty("sha256", out var sha) ? sha.GetString() ?? string.Empty : string.Empty
            });
        }
        return result;
    }

    public async Task<bool> InstallPluginZipAsync(string filePath)
    {
        var bytes = await File.ReadAllBytesAsync(filePath);
        using var content = new ByteArrayContent(bytes);
        using var res = await _transport.Http.PostAsync(_transport.BuildUrl("/api/plugins/install-zip"), content);
        return res.IsSuccessStatusCode;
    }

    public async Task<bool> UninstallPluginAsync(string pluginId)
    {
        using var res = await _transport.Http.DeleteAsync(
            _transport.BuildUrl($"/api/plugins/{Uri.EscapeDataString(pluginId)}")
        );
        return res.IsSuccessStatusCode;
    }

    public async Task<bool> SetPluginModeAsync(string pluginId, string mode)
    {
        using var res = await _transport.Http.PatchAsJsonAsync(
            _transport.BuildUrl($"/api/plugins/{Uri.EscapeDataString(pluginId)}/mode"),
            new { mode }
        );
        return res.IsSuccessStatusCode;
    }

    public async Task<bool> InstallLxScriptAsync(string code, string filename = "custom-lx.js")
    {
        using var res = await _transport.Http.PostAsJsonAsync(_transport.BuildUrl("/api/lx-sources"), new { code, filename });
        return res.IsSuccessStatusCode;
    }

    public sealed record PluginForceUpdateStatusPayload(
        string State,
        bool Blocking,
        long Revision,
        string Message,
        int FailedCount,
        int UpdatedCount
    );

    public sealed record BootstrapSnapshot(
        bool Configured,
        string DiscoveryMode,
        string RepoUrl,
        string CatalogName,
        bool DisclaimerAccepted,
        List<PluginRepoPluginItem> Platforms,
        bool Stale,
        bool HasError,
        PluginForceUpdateStatusPayload? PluginUpdateStatus = null
    );

    public async Task<PluginForceUpdateStatusPayload?> GetPluginUpdateStatusAsync()
    {
        using var doc = await _transport.GetJsonAsync("/api/plugins/update-status");
        return doc is null ? null : ParseForceUpdateStatus(doc.RootElement);
    }

    public async Task<PluginForceUpdateStatusPayload?> TriggerForcePluginUpdateAsync()
    {
        var text = await _transport.PostJsonStrictAsync("/api/plugins/force-update", new { refresh = true });
        using var doc = JsonDocument.Parse(text);
        return ParseForceUpdateStatus(doc.RootElement);
    }

    public async Task<BootstrapSnapshot> GetBootstrapAsync(bool refresh = false)
    {
        var path = refresh ? "/api/bootstrap?refresh=1" : "/api/bootstrap";
        var json = await _transport.Http.GetStringAsync(_transport.BuildUrl(path));
        return ParseBootstrapJson(json);
    }

    public async Task<BootstrapSnapshot> SetBootstrapConfigAsync(string repoUrl, bool reset = false)
    {
        var text = await _transport.PostJsonStrictAsync("/api/bootstrap/config", new { repoUrl, reset });
        return ParseBootstrapJson(text);
    }

    public async Task<bool> AcceptDisclaimerAsync()
    {
        try
        {
            using var res = await _transport.Http.PostAsJsonAsync(
                _transport.BuildUrl("/api/bootstrap/disclaimer"),
                new { accepted = true }
            );
            return res.IsSuccessStatusCode;
        }
        catch
        {
            return false;
        }
    }

    public sealed record InstallResult(int Installed, int Requested, string? Error, bool Stale);

    public async Task<InstallResult> ConnectBootstrapPlatformsAsync(
        IEnumerable<string> ids,
        bool acceptDisclaimer = false
    )
    {
        var requested = ids.Where(id => !string.IsNullOrWhiteSpace(id)).Distinct(StringComparer.Ordinal).ToArray();
        if (requested.Length == 0) throw new InvalidOperationException("请选择要安装的插件");
        // 连接时桥接会重新解析目录并比较版本，禁止旧页面强制覆盖已安装的新版。
        var text = await _transport.PostJsonStrictAsync(
            "/api/bootstrap/connect",
            new { ids = requested, force = false, acceptDisclaimer }
        );
        using var doc = JsonDocument.Parse(text);
        var root = doc.RootElement;
        var confirmed = new HashSet<string>(StringComparer.Ordinal);
        if (root.TryGetProperty("installed", out var installed) && installed.ValueKind == JsonValueKind.Array)
        {
            foreach (var id in installed.EnumerateArray())
                if (id.ValueKind == JsonValueKind.String) confirmed.Add(id.GetString()!);
        }
        string? error = null;
        if (root.TryGetProperty("failed", out var failures) && failures.ValueKind == JsonValueKind.Array)
        {
            foreach (var failure in failures.EnumerateArray())
            {
                if (failure.TryGetProperty("id", out var id)) confirmed.Remove(id.GetString() ?? "");
                error ??= failure.TryGetProperty("error", out var detail) && detail.ValueKind == JsonValueKind.String
                    ? detail.GetString() : "插件安装失败";
            }
        }
        var count = requested.Count(confirmed.Contains);
        if (root.TryGetProperty("ok", out var ok) && ok.ValueKind == JsonValueKind.False)
            error ??= "桥接服务报告安装失败";
        if (count != requested.Length) error ??= "桥接服务未确认所选插件已安装";
        var stale = root.TryGetProperty("stale", out var st) && st.ValueKind == JsonValueKind.True;
        return new InstallResult(count, requested.Length, error, stale);
    }

    public async Task<bool> InstallPluginFromUrlAsync(string url, string? sha256)
    {
        using var res = await _transport.Http.PostAsJsonAsync(
            _transport.BuildUrl("/api/plugins/install-url"),
            new { url, sha256 }
        );
        return res.IsSuccessStatusCode;
    }

    private static BootstrapSnapshot ParseBootstrapJson(string json)
    {
        using var doc = JsonDocument.Parse(json);
        var root = doc.RootElement;
        var stale = root.TryGetProperty("stale", out var st) && st.ValueKind == JsonValueKind.True;
        var hasError = root.TryGetProperty("error", out var err) && !string.IsNullOrWhiteSpace(err.ToString());
        var configured = root.TryGetProperty("configured", out var c) && c.GetBoolean();
        var discoveryMode = root.TryGetProperty("discoveryMode", out var dm) && dm.ValueKind == JsonValueKind.String
            ? dm.GetString() ?? "community"
            : "community";
        var repoUrl = root.TryGetProperty("repoUrl", out var ru) && ru.ValueKind == JsonValueKind.String
            ? ru.GetString() ?? string.Empty
            : string.Empty;
        var name = root.TryGetProperty("catalogName", out var cn) ? cn.GetString() ?? string.Empty : string.Empty;
        var disclaimerAccepted = root.TryGetProperty("disclaimerAccepted", out var da) && da.GetBoolean();
        var list = new List<PluginRepoPluginItem>();
        if (root.TryGetProperty("availablePlatforms", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var p in arr.EnumerateArray())
            {
                var dl = p.TryGetProperty("url", out var u) ? u.GetString() ?? string.Empty : string.Empty;
                if (string.IsNullOrWhiteSpace(dl)) continue;
                var badges = new List<string>();
                if (p.TryGetProperty("authBadges", out var bArr) && bArr.ValueKind == JsonValueKind.Array)
                {
                    foreach (var b in bArr.EnumerateArray())
                    {
                        var txt = b.GetString();
                        if (!string.IsNullOrWhiteSpace(txt)) badges.Add(txt);
                    }
                }
                var iconUrl = p.TryGetProperty("iconUrl", out var ic) && ic.ValueKind == JsonValueKind.String
                    ? ic.GetString()
                    : null;
                list.Add(new PluginRepoPluginItem
                {
                    Id = p.TryGetProperty("id", out var id) ? id.GetString() ?? dl : dl,
                    Name = p.TryGetProperty("name", out var n) ? n.GetString() ?? "未命名平台" : "未命名平台",
                    ShortName = p.TryGetProperty("shortName", out var sn) && sn.ValueKind == JsonValueKind.String
                        ? sn.GetString() ?? string.Empty
                        : string.Empty,
                    Version = p.TryGetProperty("version", out var v) ? v.GetString() ?? "" : "",
                    InstalledVersion = p.TryGetProperty("installedVersion", out var iv) && iv.ValueKind == JsonValueKind.String
                        ? iv.GetString() ?? string.Empty
                        : string.Empty,
                    Description = p.TryGetProperty("description", out var d) ? d.GetString() ?? "免登录即听访客音源" : "免登录即听访客音源",
                    BrandColor = p.TryGetProperty("brandColor", out var bc) && bc.ValueKind == JsonValueKind.String
                        ? bc.GetString() ?? "#5E9EFF"
                        : "#5E9EFF",
                    Glyph = p.TryGetProperty("glyph", out var gl) && gl.ValueKind == JsonValueKind.String
                        ? gl.GetString() ?? "♪"
                        : "♪",
                    IconUrl = string.IsNullOrWhiteSpace(iconUrl) ? null : iconUrl,
                    AuthBadges = badges,
                    Url = dl,
                    Sha256 = p.TryGetProperty("sha256", out var s) ? s.GetString() : null,
                    Installed = p.TryGetProperty("installed", out var inst) && inst.GetBoolean(),
                    UpdateAvailable = p.TryGetProperty("updateAvailable", out var upd) && upd.GetBoolean(),
                    Enabled = p.TryGetProperty("enabled", out var en) && en.GetBoolean(),
                });
            }
        }
        else if (!hasError) throw new JsonException("目录未返回插件列表");
        PluginForceUpdateStatusPayload? updateStatus = null;
        if (root.TryGetProperty("pluginUpdateStatus", out var us) && us.ValueKind == JsonValueKind.Object)
        {
            updateStatus = ParseForceUpdateStatus(us);
        }
        return new BootstrapSnapshot(
            configured, discoveryMode, repoUrl, name, disclaimerAccepted, list, stale, hasError, updateStatus);
    }

    private static PluginForceUpdateStatusPayload? ParseForceUpdateStatus(JsonElement el)
    {
        if (el.ValueKind != JsonValueKind.Object) return null;
        var state = el.TryGetProperty("state", out var st) && st.ValueKind == JsonValueKind.String
            ? st.GetString() ?? "idle"
            : "idle";
        var blocking = el.TryGetProperty("blocking", out var blk) && blk.ValueKind == JsonValueKind.True;
        var rev = el.TryGetProperty("revision", out var rv) && rv.TryGetInt64(out var parsedRev) ? parsedRev : 0L;
        var msg = el.TryGetProperty("message", out var m) && m.ValueKind == JsonValueKind.String
            ? m.GetString() ?? string.Empty
            : string.Empty;
        var failedCount = el.TryGetProperty("failedCount", out var fc) && fc.TryGetInt32(out var parsedFc) ? parsedFc : 0;
        var updatedCount = el.TryGetProperty("updatedIds", out var ui) && ui.ValueKind == JsonValueKind.Array
            ? ui.GetArrayLength()
            : 0;
        return new PluginForceUpdateStatusPayload(state, blocking, rev, msg, failedCount, updatedCount);
    }
}
