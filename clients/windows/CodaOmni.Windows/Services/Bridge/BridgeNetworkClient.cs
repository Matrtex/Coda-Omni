// Windows 端全局网络与代理 Bridge 客户端：对接 /api/network/proxy 读写与多通道连通性延迟实测。

using System.Text.Json;
using System.Windows.Media;

namespace CodaOmni.Windows.Services;

public sealed class NetworkProxyConfigDto
{
    public string Mode { get; set; } = "system";
    public string Protocol { get; set; } = "http";
    public string Host { get; set; } = "127.0.0.1";
    public int Port { get; set; } = 7890;
    public string Username { get; set; } = string.Empty;
    public string Password { get; set; } = string.Empty;
    public string Scope { get; set; } = "overseas";
}

public sealed class NetworkProxyStatusDto
{
    public NetworkProxyConfigDto Config { get; init; } = new();
    public string DetectedSystemProxy { get; init; } = string.Empty;
    public string EffectiveProxy { get; init; } = string.Empty;
    public bool Active { get; init; }
}

public sealed class ProxyProbeResultItem
{
    public string Name { get; init; } = string.Empty;
    public bool Ok { get; init; }
    public int Status { get; init; }
    public long LatencyMs { get; init; }
    public string Message { get; init; } = string.Empty;

    public string StatusText => Ok ? $"{LatencyMs} ms" : (string.IsNullOrWhiteSpace(Message) ? "不可达" : Message);

    public Brush IndicatorBrush
    {
        get
        {
            var c = Ok ? Color.FromRgb(0x22, 0xC5, 0x5E) : Color.FromRgb(0xFA, 0x2D, 0x48);
            var b = new SolidColorBrush(c);
            b.Freeze();
            return b;
        }
    }
}

public sealed class BridgeNetworkClient
{
    private readonly BridgeHttpTransport _transport;

    public BridgeNetworkClient(BridgeHttpTransport transport)
    {
        _transport = transport;
    }

    public async Task<NetworkProxyStatusDto?> GetProxyStatusAsync()
    {
        using var doc = await _transport.GetJsonAsync("/api/network/proxy");
        return doc is null ? null : ParseStatus(doc.RootElement);
    }

    public async Task<NetworkProxyStatusDto> SaveProxyConfigAsync(NetworkProxyConfigDto cfg)
    {
        var text = await _transport.PutJsonStrictAsync("/api/network/proxy", new
        {
            mode = cfg.Mode,
            protocol = cfg.Protocol,
            host = cfg.Host,
            port = cfg.Port,
            username = cfg.Username,
            password = cfg.Password,
            scope = cfg.Scope,
        });
        using var doc = JsonDocument.Parse(text);
        return ParseStatus(doc.RootElement);
    }

    public async Task<(string EffectiveProxy, List<ProxyProbeResultItem> Probes)> TestProxyAsync(NetworkProxyConfigDto? preview = null)
    {
        object body = preview is null
            ? new { }
            : new
            {
                mode = preview.Mode,
                protocol = preview.Protocol,
                host = preview.Host,
                port = preview.Port,
                username = preview.Username,
                password = preview.Password,
                scope = preview.Scope,
            };
        var text = await _transport.PostJsonStrictAsync("/api/network/proxy/test", body);
        using var doc = JsonDocument.Parse(text);
        var root = doc.RootElement;
        var eff = root.TryGetProperty("effectiveProxy", out var ep) ? ep.GetString() ?? string.Empty : string.Empty;
        var list = new List<ProxyProbeResultItem>();
        if (root.TryGetProperty("probes", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var el in arr.EnumerateArray())
            {
                list.Add(new ProxyProbeResultItem
                {
                    Name = el.TryGetProperty("name", out var n) ? n.GetString() ?? string.Empty : string.Empty,
                    Ok = el.TryGetProperty("ok", out var ok) && ok.GetBoolean(),
                    Status = el.TryGetProperty("status", out var st) && st.ValueKind == JsonValueKind.Number ? st.GetInt32() : 0,
                    LatencyMs = el.TryGetProperty("latencyMs", out var ms) && ms.ValueKind == JsonValueKind.Number ? ms.GetInt64() : 0,
                    Message = el.TryGetProperty("message", out var msg) && msg.ValueKind == JsonValueKind.String
                        ? msg.GetString() ?? string.Empty
                        : (el.TryGetProperty("detail", out var det) ? det.GetString() ?? string.Empty : string.Empty),
                });
            }
        }
        return (eff, list);
    }

    private static NetworkProxyStatusDto ParseStatus(JsonElement root)
    {
        var cfg = new NetworkProxyConfigDto();
        if (root.TryGetProperty("config", out var c) && c.ValueKind == JsonValueKind.Object)
        {
            cfg.Mode = c.TryGetProperty("mode", out var m) ? m.GetString() ?? "system" : "system";
            cfg.Protocol = c.TryGetProperty("protocol", out var p) ? p.GetString() ?? "http" : "http";
            cfg.Host = c.TryGetProperty("host", out var h) ? h.GetString() ?? "127.0.0.1" : "127.0.0.1";
            cfg.Port = c.TryGetProperty("port", out var pt) && pt.ValueKind == JsonValueKind.Number ? pt.GetInt32() : 7890;
            cfg.Username = c.TryGetProperty("username", out var u) ? u.GetString() ?? string.Empty : string.Empty;
            cfg.Password = c.TryGetProperty("password", out var pw) ? pw.GetString() ?? string.Empty : string.Empty;
            cfg.Scope = c.TryGetProperty("scope", out var sc) ? sc.GetString() ?? "overseas" : "overseas";
        }
        var eff = root.TryGetProperty("effectiveProxy", out var ef) ? ef.GetString() ?? string.Empty : string.Empty;
        var active = (root.TryGetProperty("active", out var ac) && ac.ValueKind == JsonValueKind.True)
            || !string.IsNullOrWhiteSpace(eff);
        return new NetworkProxyStatusDto
        {
            Config = cfg,
            DetectedSystemProxy = root.TryGetProperty("detectedSystemProxy", out var ds) ? ds.GetString() ?? string.Empty : string.Empty,
            EffectiveProxy = eff,
            Active = active,
        };
    }
}
