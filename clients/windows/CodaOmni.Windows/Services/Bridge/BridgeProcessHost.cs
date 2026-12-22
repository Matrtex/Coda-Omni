// 内置轻量 Rust 桥接引擎自动托管器：按环境变量、同目录、内嵌资源与开发回退顺序查找并静默托管 coda-bridge.exe。

using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Reflection;
using System.Text.Json;

namespace CodaOmni.Windows.Services;

public sealed class BridgeProcessHost : IDisposable
{
    private const string EmbeddedBridgeResourceName = "CodaOmni.EmbeddedBridge.exe";
    private Process? _process;

    /// <summary>确保本地 Bridge 在线；若未启动则查找或释放内嵌的 coda-bridge.exe 并静默运行。</summary>
    public async Task<bool> EnsureStartedAsync(string baseUrl)
    {
        if (await IsHealthyAsync(baseUrl)) return true;

        var port = 4318;
        if (Uri.TryCreate(baseUrl, UriKind.Absolute, out var parsed) && parsed.Port > 0)
        {
            port = parsed.Port;
        }
        if (port == 4318)
        {
            StopStaleBridgeProcesses();
        }
        var exePath = LocateOrExtractBridgeExecutable();
        if (string.IsNullOrEmpty(exePath)) return false;

        try
        {
            var dataDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "CodaOmni",
                "bridge-data"
            );
            Directory.CreateDirectory(dataDir);

            var psi = new ProcessStartInfo
            {
                FileName = exePath,
                WorkingDirectory = Path.GetDirectoryName(exePath) ?? AppContext.BaseDirectory,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = false,
                RedirectStandardError = false,
            };
            psi.Environment["CODA_BRIDGE_HOST"] = "127.0.0.1";
            psi.Environment["CODA_BRIDGE_PORT"] = port.ToString();
            psi.Environment["CODA_DATA_DIR"] = dataDir;
            var sidecarRepoUrl = TryReadSidecarBootstrapUrl();
            if (!string.IsNullOrWhiteSpace(sidecarRepoUrl) &&
                string.IsNullOrWhiteSpace(Environment.GetEnvironmentVariable("CODA_BOOTSTRAP_REPO_URL")))
            {
                psi.Environment["CODA_BOOTSTRAP_REPO_URL"] = sidecarRepoUrl;
            }

            _process = Process.Start(psi);
            if (_process is null) return false;

            for (var i = 0; i < 24; i++)
            {
                if (_process.HasExited) return false;
                if (await IsHealthyAsync(baseUrl)) return true;
                await Task.Delay(120);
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
            // 仅复用包含纯插件按需架构、代理音流、目录详情、网络代理与歌单分组的最新内核，自动淘汰旧版残留进程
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

    private static void StopStaleBridgeProcesses()
    {
        try
        {
            foreach (var proc in Process.GetProcesses())
            {
                try
                {
                    if (proc.ProcessName.StartsWith("coda-bridge", StringComparison.OrdinalIgnoreCase))
                    {
                        proc.Kill(entireProcessTree: true);
                        proc.WaitForExit(1000);
                    }
                }
                catch
                {
                    // 忽略无权限或已退出进程
                }
                finally
                {
                    proc.Dispose();
                }
            }
        }
        catch
        {
            // 忽略枚举进程异常
        }
    }

    private static string? LocateOrExtractBridgeExecutable()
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

        // 单文件发布包优先使用程序集内嵌引擎资源，避免耦合仓库目录结构
        var extracted = TryExtractEmbeddedBridge();
        if (!string.IsNullOrEmpty(extracted)) return extracted;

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

    private static string? TryExtractEmbeddedBridge()
    {
        try
        {
            var asm = Assembly.GetExecutingAssembly();
            using var stream = asm.GetManifestResourceStream(EmbeddedBridgeResourceName);
            if (stream is null) return null;

            var runtimeDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "CodaOmni",
                "runtime"
            );
            Directory.CreateDirectory(runtimeDir);
            var targetPath = Path.Combine(runtimeDir, $"coda-bridge-{stream.Length}.exe");

            var needExtract = !File.Exists(targetPath) || new FileInfo(targetPath).Length != stream.Length;
            if (needExtract)
            {
                var tempPath = targetPath + ".tmp";
                using (var fs = File.Create(tempPath))
                {
                    stream.CopyTo(fs);
                }
                File.Move(tempPath, targetPath, overwrite: true);
            }
            return targetPath;
        }
        catch
        {
            return null;
        }
    }

    public void Dispose()
    {
        try
        {
            if (_process is not null && !_process.HasExited)
            {
                _process.Kill(entireProcessTree: true);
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
