// Bridge 插件、洛雪脚本与云端目录管理客户端。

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

    public async Task<(bool Configured, string CatalogName, List<PluginRepoPluginItem> Platforms)> GetBootstrapAsync()
    {
        try
        {
            var json = await _transport.Http.GetStringAsync(_transport.BuildUrl("/api/bootstrap"));
            return ParseBootstrapJson(json);
        }
        catch
        {
            return (false, string.Empty, new List<PluginRepoPluginItem>());
        }
    }

    public async Task<(bool Configured, string CatalogName, List<PluginRepoPluginItem> Platforms)> SetBootstrapConfigAsync(string repoUrl)
    {
        var text = await _transport.PostJsonStrictAsync("/api/bootstrap/config", new { repoUrl });
        return ParseBootstrapJson(text);
    }

    public async Task<int> ConnectBootstrapPlatformsAsync(IEnumerable<string> ids)
    {
        var text = await _transport.PostJsonStrictAsync("/api/bootstrap/connect", new { ids = ids.ToArray() });
        using var doc = JsonDocument.Parse(text);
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

    private static (bool Configured, string CatalogName, List<PluginRepoPluginItem> Platforms) ParseBootstrapJson(string json)
    {
        using var doc = JsonDocument.Parse(json);
        var root = doc.RootElement;
        var configured = root.TryGetProperty("configured", out var c) && c.GetBoolean();
        var name = root.TryGetProperty("catalogName", out var cn) ? cn.GetString() ?? string.Empty : string.Empty;
        var list = new List<PluginRepoPluginItem>();
        if (root.TryGetProperty("availablePlatforms", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var p in arr.EnumerateArray())
            {
                var dl = p.TryGetProperty("url", out var u) ? u.GetString() ?? string.Empty : string.Empty;
                if (string.IsNullOrWhiteSpace(dl)) continue;
                list.Add(new PluginRepoPluginItem
                {
                    Id = p.TryGetProperty("id", out var id) ? id.GetString() ?? dl : dl,
                    Name = p.TryGetProperty("name", out var n) ? n.GetString() ?? "未命名平台" : "未命名平台",
                    Version = p.TryGetProperty("version", out var v) ? v.GetString() ?? "1.0.0" : "1.0.0",
                    Description = p.TryGetProperty("description", out var d) ? d.GetString() ?? "免登录即听访客音源" : "免登录即听访客音源",
                    Url = dl,
                    Sha256 = p.TryGetProperty("sha256", out var s) ? s.GetString() : null,
                    Installed = p.TryGetProperty("installed", out var inst) && inst.GetBoolean(),
                });
            }
        }
        return (configured, name, list);
    }
}
