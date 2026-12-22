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
        if (doc is null || !doc.RootElement.TryGetProperty("plugins", out var arr)) return result;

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

    public sealed record BootstrapSnapshot(
        bool Configured,
        string DiscoveryMode,
        string RepoUrl,
        string CatalogName,
        bool DisclaimerAccepted,
        List<PluginRepoPluginItem> Platforms
    );

    public async Task<BootstrapSnapshot> GetBootstrapAsync(bool refresh = false)
    {
        try
        {
            var path = refresh ? "/api/bootstrap?refresh=1" : "/api/bootstrap";
            var json = await _transport.Http.GetStringAsync(_transport.BuildUrl(path));
            return ParseBootstrapJson(json);
        }
        catch
        {
            return new BootstrapSnapshot(false, "community", string.Empty, string.Empty, false, new List<PluginRepoPluginItem>());
        }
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

    public async Task<int> ConnectBootstrapPlatformsAsync(
        IEnumerable<string> ids,
        bool force = false,
        bool acceptDisclaimer = false
    )
    {
        var text = await _transport.PostJsonStrictAsync(
            "/api/bootstrap/connect",
            new { ids = ids.ToArray(), force, acceptDisclaimer }
        );
        using var doc = JsonDocument.Parse(text);
        if (doc.RootElement.TryGetProperty("failed", out var failArr)
            && failArr.ValueKind == JsonValueKind.Array
            && failArr.GetArrayLength() > 0)
        {
            var firstErr = failArr[0].TryGetProperty("error", out var eEl) ? eEl.GetString() : "下载失败";
            var okCount = doc.RootElement.TryGetProperty("installed", out var okArr) ? okArr.GetArrayLength() : 0;
            if (okCount == 0) throw new InvalidOperationException(firstErr ?? "下载插件失败");
        }
        return doc.RootElement.TryGetProperty("installed", out var arr) && arr.ValueKind == JsonValueKind.Array
            ? arr.GetArrayLength()
            : 0;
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
                    Version = p.TryGetProperty("version", out var v) ? v.GetString() ?? "1.0.0" : "1.0.0",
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
        return new BootstrapSnapshot(configured, discoveryMode, repoUrl, name, disclaimerAccepted, list);
    }
}
