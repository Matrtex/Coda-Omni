// Windows 原生安装、已安装检测、覆盖升级与卸载引擎：识别本机旧安装、保留用户数据安全升级与干净卸载。

using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace CodaOmni.Setup;

public sealed record ExistingInstallInfo(
    string InstallDir,
    string InstalledVersion,
    DateTime? LastModifiedUtc,
    bool IsUpgradeAvailable);

public static class InstallerEngine
{
    private const string PayloadResourceName = "CodaOmni.Payload.zip";
    private const string UninstallRegPath = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Coda-Omni";

    public static string AppVersion
    {
        get
        {
            var v = Assembly.GetExecutingAssembly().GetName().Version;
            return v is not null ? $"{v.Major}.{v.Minor}.{Math.Max(0, v.Build)}" : "0.1.6";
        }
    }

    public static string DefaultInstallDir =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Coda-Omni");

    public static bool HasEmbeddedPayload =>
        Assembly.GetExecutingAssembly().GetManifestResourceInfo(PayloadResourceName) is not null;

    /// 检测本机是否已安装 Coda-Omni（优先读取注册表安装路径与版本号，再回退检查默认及指定安装目录）。
    public static ExistingInstallInfo? DetectExistingInstallation(string? preferredDir = null)
    {
        string? regDir = null;
        string? regVersion = null;
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(UninstallRegPath);
            if (key is not null)
            {
                regDir = key.GetValue("InstallLocation") as string;
                regVersion = key.GetValue("DisplayVersion") as string;
            }
        }
        catch
        {
            // 忽略注册表访问受限
        }

        var candidates = new List<string>();
        if (!string.IsNullOrWhiteSpace(regDir)) candidates.Add(regDir.Trim());
        if (!string.IsNullOrWhiteSpace(preferredDir)) candidates.Add(preferredDir.Trim());
        candidates.Add(DefaultInstallDir);

        foreach (var dir in candidates.Distinct(StringComparer.OrdinalIgnoreCase))
        {
            var exePath = Path.Combine(dir, "CodaOmni.exe");
            if (!File.Exists(exePath)) continue;

            var ver = regVersion;
            if (string.IsNullOrWhiteSpace(ver))
            {
                try
                {
                    var fvi = FileVersionInfo.GetVersionInfo(exePath);
                    ver = NormalizeVersion(fvi.ProductVersion ?? fvi.FileVersion);
                }
                catch
                {
                    ver = null;
                }
            }
            var finalVer = string.IsNullOrWhiteSpace(ver) ? AppVersion : NormalizeVersion(ver);
            DateTime? modified = null;
            try { modified = File.GetLastWriteTimeUtc(exePath); } catch { }
            var upgradeAvailable = CompareVersion(AppVersion, finalVer) > 0;
            return new ExistingInstallInfo(dir, finalVer, modified, upgradeAvailable);
        }

        return null;
    }

    public static int CompareVersion(string a, string b)
    {
        var pa = ParseVersionParts(a);
        var pb = ParseVersionParts(b);
        for (var i = 0; i < 3; i++)
        {
            if (pa[i] != pb[i]) return pa[i].CompareTo(pb[i]);
        }
        return 0;
    }

    private static string NormalizeVersion(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return AppVersion;
        var clean = raw.Trim().TrimStart('v', 'V').Split('+', '-')[0];
        var parts = clean.Split('.', StringSplitOptions.RemoveEmptyEntries);
        return parts.Length >= 3 ? $"{parts[0]}.{parts[1]}.{parts[2]}" : clean;
    }

    private static int[] ParseVersionParts(string raw)
    {
        var clean = NormalizeVersion(raw);
        var parts = clean.Split('.');
        var nums = new int[3];
        for (var i = 0; i < Math.Min(3, parts.Length); i++)
        {
            int.TryParse(parts[i], out nums[i]);
        }
        return nums;
    }

    public static async Task<bool> InstallAsync(
        string installDir,
        bool createDesktop,
        bool createStartMenu,
        IProgress<(int Percent, string Status)>? progress)
    {
        try
        {
            progress?.Report((6, "正在安全关闭正在运行的 Coda-Omni 进程…"));
            StopRunningInstances();
            await Task.Delay(260);

            Directory.CreateDirectory(installDir);
            progress?.Report((14, "正在释放原生客户端与音频桥接引擎…"));

            using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(PayloadResourceName);
            if (stream is null)
            {
                progress?.Report((0, "安装包未嵌入程序载荷，请通过 tools/build_release.py 构建正式安装包。"));
                return false;
            }

            using (var archive = new ZipArchive(stream, ZipArchiveMode.Read))
            {
                var entries = archive.Entries.Where(e => !string.IsNullOrEmpty(e.Name)).ToList();
                var total = Math.Max(1, entries.Count);
                for (var i = 0; i < entries.Count; i++)
                {
                    var entry = entries[i];
                    var destPath = Path.GetFullPath(Path.Combine(installDir, entry.FullName));
                    var rootFull = Path.GetFullPath(installDir);
                    if (!destPath.StartsWith(rootFull, StringComparison.OrdinalIgnoreCase)) continue;
                    Directory.CreateDirectory(Path.GetDirectoryName(destPath)!);
                    entry.ExtractToFile(destPath, overwrite: true);
                    var pct = 16 + (int)Math.Round(((i + 1) / (double)total) * 66.0);
                    progress?.Report((pct, $"正在写入 {entry.Name}"));
                }
            }

            progress?.Report((86, "正在注册 Windows「应用和功能」卸载清单…"));
            var selfExe = Environment.ProcessPath;
            var uninstallExe = Path.Combine(installDir, "Uninstall.exe");
            if (!string.IsNullOrWhiteSpace(selfExe) && File.Exists(selfExe)
                && !string.Equals(Path.GetFullPath(selfExe), Path.GetFullPath(uninstallExe), StringComparison.OrdinalIgnoreCase))
            {
                File.Copy(selfExe, uninstallExe, overwrite: true);
            }

            var mainExe = Path.Combine(installDir, "CodaOmni.exe");
            RegisterUninstallEntry(installDir, mainExe, uninstallExe);

            progress?.Report((94, "正在更新开始菜单与快捷方式…"));
            if (createStartMenu)
            {
                var startDir = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.Programs),
                    "Coda-Omni"
                );
                Directory.CreateDirectory(startDir);
                CreateShortcut(Path.Combine(startDir, "Coda-Omni.lnk"), mainExe, installDir, "Coda-Omni 全平台原生音乐客户端");
                CreateShortcut(Path.Combine(startDir, "卸载 Coda-Omni.lnk"), uninstallExe, installDir, "卸载 Coda-Omni", "/UNINSTALL");
            }
            if (createDesktop)
            {
                var desktopLnk = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory),
                    "Coda-Omni.lnk"
                );
                CreateShortcut(desktopLnk, mainExe, installDir, "Coda-Omni 全平台原生音乐客户端");
            }

            RefreshShellIconCache();
            progress?.Report((100, "已完成安装，随时可以启动 Coda-Omni。"));
            return true;
        }
        catch (Exception ex)
        {
            progress?.Report((0, $"安装过程出现错误：{ex.Message}"));
            return false;
        }
    }

    public static async Task<bool> UninstallAsync(
        string installDir,
        IProgress<(int Percent, string Status)>? progress = null)
    {
        try
        {
            progress?.Report((15, "正在停止正在运行的 Coda-Omni 服务…"));
            StopRunningInstances();
            await Task.Delay(250);

            try
            {
                using var key = Registry.CurrentUser.OpenSubKey(UninstallRegPath);
                if (key?.GetValue("InstallLocation") is string regDir && !string.IsNullOrWhiteSpace(regDir))
                {
                    installDir = regDir;
                }
            }
            catch
            {
                // 忽略注册表读取异常
            }

            progress?.Report((45, "正在清理开始菜单、桌面快捷方式与系统清单…"));
            try { Registry.CurrentUser.DeleteSubKeyTree(UninstallRegPath, throwOnMissingSubKey: false); } catch { }

            var desktopLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Coda-Omni.lnk");
            try { if (File.Exists(desktopLnk)) File.Delete(desktopLnk); } catch { }

            var startDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Coda-Omni");
            try { if (Directory.Exists(startDir)) Directory.Delete(startDir, recursive: true); } catch { }

            progress?.Report((78, "正在移除应用程序文件（保留您的个人歌单与数据）…"));
            if (Directory.Exists(installDir))
            {
                var selfPath = Environment.ProcessPath ?? string.Empty;
                var runningInsideInstallDir = !string.IsNullOrWhiteSpace(selfPath)
                    && Path.GetFullPath(selfPath).StartsWith(Path.GetFullPath(installDir), StringComparison.OrdinalIgnoreCase);

                if (runningInsideInstallDir)
                {
                    var cmd = $"/c ping 127.0.0.1 -n 3 > nul & rd /s /q \"{installDir}\"";
                    Process.Start(new ProcessStartInfo("cmd.exe", cmd) { CreateNoWindow = true, UseShellExecute = false });
                }
                else
                {
                    try
                    {
                        Directory.Delete(installDir, recursive: true);
                    }
                    catch
                    {
                        var cmd = $"/c ping 127.0.0.1 -n 2 > nul & rd /s /q \"{installDir}\"";
                        Process.Start(new ProcessStartInfo("cmd.exe", cmd) { CreateNoWindow = true, UseShellExecute = false });
                    }
                }
            }

            RefreshShellIconCache();
            progress?.Report((100, "已从本机干净卸载 Coda-Omni。"));
            return true;
        }
        catch (Exception ex)
        {
            progress?.Report((0, $"卸载失败：{ex.Message}"));
            return false;
        }
    }

    public static void LaunchInstalledApp(string installDir)
    {
        var mainExe = Path.Combine(installDir, "CodaOmni.exe");
        if (!File.Exists(mainExe)) return;
        Process.Start(new ProcessStartInfo(mainExe)
        {
            WorkingDirectory = installDir,
            UseShellExecute = true
        });
    }

    private static void RegisterUninstallEntry(string installDir, string mainExe, string uninstallExe)
    {
        long totalBytes = 0;
        foreach (var file in Directory.EnumerateFiles(installDir, "*", SearchOption.AllDirectories))
        {
            totalBytes += new FileInfo(file).Length;
        }
        using var key = Registry.CurrentUser.CreateSubKey(UninstallRegPath);
        key.SetValue("DisplayName", "Coda-Omni");
        key.SetValue("DisplayVersion", AppVersion);
        key.SetValue("Publisher", "Coda-Omni Contributors (Noncommercial)");
        key.SetValue("DisplayIcon", $"{mainExe},0");
        key.SetValue("InstallLocation", installDir);
        key.SetValue("UninstallString", $"\"{uninstallExe}\" /UNINSTALL");
        key.SetValue("QuietUninstallString", $"\"{uninstallExe}\" /UNINSTALL /SILENT");
        key.SetValue("EstimatedSize", (int)Math.Max(1, totalBytes / 1024), RegistryValueKind.DWord);
        key.SetValue("NoModify", 1, RegistryValueKind.DWord);
        key.SetValue("NoRepair", 1, RegistryValueKind.DWord);
    }

    private static void CreateShortcut(string shortcutPath, string targetPath, string workDir, string desc, string arguments = "")
    {
        try
        {
            var shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType is null) return;
            dynamic? shell = Activator.CreateInstance(shellType);
            if (shell is null) return;
            dynamic link = shell.CreateShortcut(shortcutPath);
            link.TargetPath = targetPath;
            link.WorkingDirectory = workDir;
            link.Description = desc;
            link.IconLocation = $"{targetPath},0";
            if (!string.IsNullOrEmpty(arguments)) link.Arguments = arguments;
            link.Save();
        }
        catch
        {
            // 忽略桌面或开始菜单权限受限导致的快捷方式异常
        }
    }

    [DllImport("shell32.dll")]
    private static extern void SHChangeNotify(uint wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);

    /// 通知 Windows 外壳刷新桌面、开始菜单与任务栏图标缓存，确保覆盖升级后立刻显示新 Logo。
    private static void RefreshShellIconCache()
    {
        try
        {
            const uint shcneAssocChanged = 0x08000000;
            const uint shcnfIdList = 0x0000;
            SHChangeNotify(shcneAssocChanged, shcnfIdList, IntPtr.Zero, IntPtr.Zero);
        }
        catch
        {
            // 忽略外壳通知异常
        }

        try
        {
            var ie4 = Path.Combine(Environment.SystemDirectory, "ie4uinit.exe");
            if (File.Exists(ie4))
            {
                Process.Start(new ProcessStartInfo(ie4, "-show")
                {
                    CreateNoWindow = true,
                    UseShellExecute = false
                });
            }
        }
        catch
        {
            // 忽略可选图标缓存工具调用异常
        }
    }

    private static void StopRunningInstances()
    {
        foreach (var name in new[] { "CodaOmni", "coda-bridge" })
        {
            foreach (var proc in Process.GetProcesses())
            {
                try
                {
                    if (proc.ProcessName.StartsWith(name, StringComparison.OrdinalIgnoreCase)
                        && !proc.ProcessName.Contains("Setup", StringComparison.OrdinalIgnoreCase)
                        && proc.Id != Environment.ProcessId)
                    {
                        proc.Kill(entireProcessTree: true);
                        proc.WaitForExit(1200);
                    }
                }
                catch
                {
                    // 忽略无权限或已结束进程
                }
                finally
                {
                    proc.Dispose();
                }
            }
        }
    }
}
