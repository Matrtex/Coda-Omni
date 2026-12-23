// 内置轻量 Rust 桥接引擎自动托管器：按环境变量、同目录与开发回退顺序查找并静默托管 coda-bridge.exe。

using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Net.NetworkInformation;
using System.Text.Json;

namespace CodaOmni.Windows.Services;

public sealed class BridgeProcessHost : IDisposable
{
    private Process? _process;
    private readonly string _dataDirectory;

    public BridgeProcessHost(string? dataDirectory = null)
    {
        _dataDirectory = dataDirectory ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "CodaOmni", "bridge-data");
    }

    /// <summary>确保本地 Bridge 在线；未启动时静默运行随附的 coda-bridge.exe。</summary>
    public async Task<bool> EnsureStartedAsync(string baseUrl)
    {
        if (!Uri.TryCreate(baseUrl, UriKind.Absolute, out var uri)) return false;
        if (!uri.IsLoopback || uri.Scheme != Uri.UriSchemeHttp) return await IsHealthyAsync(baseUrl);
        var port = uri.Port;
        // 未监听的本机端口在 Windows 上可能触发多次 TCP 重试，先查询监听表。
        if (IsListening(port) && await IsHealthyAsync(baseUrl)) return true;
        var exePath = LocateBridgeExecutable();
        if (string.IsNullOrEmpty(exePath)) return false;

        try
        {
            Directory.CreateDirectory(_dataDirectory);
            var psi = new ProcessStartInfo
            {
                FileName = exePath,
                WorkingDirectory = Path.GetDirectoryName(exePath) ?? AppContext.BaseDirectory,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = false,
            };
            psi.Environment["CODA_BRIDGE_HOST"] = "127.0.0.1";
            psi.Environment["CODA_BRIDGE_PORT"] = port.ToString();
            psi.Environment["CODA_DATA_DIR"] = _dataDirectory;
            var sidecarRepoUrl = TryReadSidecarBootstrapUrl();
            if (!string.IsNullOrWhiteSpace(sidecarRepoUrl) &&
                string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("CODA_BOOTSTRAP_REPO_URL")))
            {
                psi.Environment["CODA_BOOTSTRAP_REPO_URL"] = sidecarRepoUrl;
            }

            var ready = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            var process = new Process { StartInfo = psi, EnableRaisingEvents = true };
            _process = process;
            process.OutputDataReceived += (_, e) =>
            {
                if (e.Data == "CODA_BRIDGE_READY") ready.TrySetResult();
            };
            process.Exited += (_, _) => ready.TrySetCanceled();
            psi.Environment["CODA_BRIDGE_READY_SIGNAL"] = "1";
            if (!process.Start()) return false;
            process.BeginOutputReadLine();
            // 旧内核无信号时以监听表兜底，避免在端口开放前发送 HTTP 请求。
            var timer = Stopwatch.StartNew();
            while (!process.HasExited && timer.Elapsed < TimeSpan.FromSeconds(12))
            {
                await Task.WhenAny(ready.Task, Task.Delay(150));
                if (ready.Task.IsCompletedSuccessfully || IsListening(port))
                    return await IsHealthyAsync(baseUrl);
            }
        }
        catch
        {
            return false;
        }
        return false;
    }

    private static async Task<bool> IsHealthyAsync(string baseUrl)
    {
        try
        {
            using var http = new HttpClient { Timeout = TimeSpan.FromMilliseconds(700) };
            using var resp = await http.GetAsync($"{baseUrl.TrimEnd('/')}/api/health");
            if (!resp.IsSuccessStatusCode) return false;
            var body = await resp.Content.ReadAsStringAsync();
            // 复用前确认进程支持当前客户端所需的桥接能力。
            return body.Contains("pluginOnlyMode", StringComparison.Ordinal)
                && body.Contains("pluginHubV1", StringComparison.Ordinal)
                && body.Contains("alwaysProxyAudio", StringComparison.Ordinal)
                && body.Contains("catalogDetail", StringComparison.Ordinal)
                && body.Contains("recommendShelves", StringComparison.Ordinal)
                && body.Contains("commentTotals", StringComparison.Ordinal)
                && body.Contains("hotSearch", StringComparison.Ordinal)
                && body.Contains("networkProxy", StringComparison.Ordinal)
                && body.Contains("nativeAuthV2", StringComparison.Ordinal)
                && body.Contains("playlistGrouping", StringComparison.Ordinal);
        }
        catch
        {
            return false;
        }
    }

    private static bool IsListening(int port)
    {
        try
        {
            return IPGlobalProperties.GetIPGlobalProperties().GetActiveTcpListeners().Any(x => x.Port == port);
        }
        catch (NetworkInformationException)
        {
            return true;
        }
    }

    private static string? LocateBridgeExecutable()
    {
        var envExe = Environment.GetEnvironmentVariable("CODA_BRIDGE_EXE");
        if (!string.IsNullOrWhiteSpace(envExe) && File.Exists(envExe)) return envExe;

        var baseDir = AppContext.BaseDirectory;
        var siblingCandidates = new[]
        {
            Path.Combine(baseDir, "coda-bridge.exe"),
            Path.Combine(baseDir, "bridge", "coda-bridge.exe"),
        };
        var sibling = siblingCandidates.FirstOrDefault(File.Exists);
        if (!string.IsNullOrEmpty(sibling)) return sibling;

        // 本地开发运行回退查找
        var cur = new DirectoryInfo(baseDir);
        for (var i = 0; i < 7 && cur is not null; i++)
        {
            var relPath = Path.Combine(cur.FullName, "server", "bridge-rs", "target", "release", "coda-bridge.exe");
            if (File.Exists(relPath)) return relPath;
            var dbgPath = Path.Combine(cur.FullName, "server", "bridge-rs", "target", "debug", "coda-bridge.exe");
            if (File.Exists(dbgPath)) return dbgPath;
            cur = cur.Parent;
        }
        return null;
    }

    private static string? TryReadSidecarBootstrapUrl()
    {
        try
        {
            var sidecarPath = Path.Combine(AppContext.BaseDirectory, "coda-bootstrap.json");
            if (!File.Exists(sidecarPath)) return null;
            using var doc = JsonDocument.Parse(File.ReadAllText(sidecarPath));
            if (doc.RootElement.TryGetProperty("repoUrl", out var prop) && prop.ValueKind == JsonValueKind.String)
            {
                var url = prop.GetString()?.Trim();
                if (!string.IsNullOrWhiteSpace(url)) return url;
            }
        }
        catch
        {
            // 忽略无效的同目录引导配置
        }
        return null;
    }

    public void Dispose()
    {
        try
        {
            if (_process is not null && !_process.HasExited)
            {
                _process.Kill(entireProcessTree: true);
                _process.WaitForExit(1500);
            }
            _process?.Dispose();
            _process = null;
        }
        catch
        {
            // 忽略退出清理异常
        }
    }
}
