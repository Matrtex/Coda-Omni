// 内置轻量 Rust 桥接引擎自动托管器：按环境变量、同目录、内嵌资源与开发回退顺序查找并静默托管 coda-bridge.exe。

using System.Diagnostics;
using System.IO;
using System.Net.Http;
using System.Reflection;

namespace CodaOmni.Windows.Services;

public sealed class BridgeProcessHost : IDisposable
{
    private const string EmbeddedBridgeResourceName = "CodaOmni.EmbeddedBridge.exe";
    private Process? _process;

    /// <summary>确保本地 Bridge 在线；若未启动则查找或释放内嵌的 coda-bridge.exe 并静默运行。</summary>
    public async Task<bool> EnsureStartedAsync(string baseUrl)
    {
        if (await IsHealthyAsync(baseUrl)) return true;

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
            psi.Environment["CODA_BRIDGE_PORT"] = "4318";
            psi.Environment["CODA_DATA_DIR"] = dataDir;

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
            using var http = new HttpClient { Timeout = TimeSpan.FromMilliseconds(500) };
            using var resp = await http.GetAsync($"{baseUrl.TrimEnd('/')}/api/health");
            return resp.IsSuccessStatusCode;
        }
        catch
        {
            return false;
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
            var targetPath = Path.Combine(runtimeDir, "coda-bridge.exe");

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
