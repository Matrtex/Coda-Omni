// Windows 原生安装向导与静默热更新入口：支持图形化安装/维护、/SILENT 热更新覆盖、/UNINSTALL 与界面截图验收。

using System.IO;
using System.Windows;

namespace CodaOmni.Setup;

public partial class App : Application
{
    protected override async void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        var args = e.Args;
        var isSilent = args.Any(a => a.Equals("/SILENT", StringComparison.OrdinalIgnoreCase)
            || a.Equals("/VERYSILENT", StringComparison.OrdinalIgnoreCase));
        var isUninstall = args.Any(a => a.Equals("/UNINSTALL", StringComparison.OrdinalIgnoreCase));
        var autoRestart = args.Any(a => a.Equals("/RESTART", StringComparison.OrdinalIgnoreCase));
        var customDir = ParseDirArg(args);

        var shotIdx = Array.FindIndex(args, a => a.Equals("--screenshot-setup", StringComparison.OrdinalIgnoreCase));
        if (shotIdx >= 0 && shotIdx + 1 < args.Length)
        {
            var outDir = args[shotIdx + 1];
            Directory.CreateDirectory(outDir);
            var previewWin = new SetupWindow(customDir ?? InstallerEngine.DefaultInstallDir, isPreviewCapture: true);
            MainWindow = previewWin;
            previewWin.Show();
            await previewWin.CaptureDesignPreviewsAsync(outDir);
            Shutdown(0);
            return;
        }

        if (isUninstall)
        {
            var existing = InstallerEngine.DetectExistingInstallation(customDir);
            var targetDir = existing?.InstallDir ?? customDir ?? InstallerEngine.DefaultInstallDir;
            if (isSilent)
            {
                await InstallerEngine.UninstallAsync(targetDir);
                Shutdown(0);
                return;
            }
            var winUninstall = new SetupWindow(targetDir, openUninstallPrompt: true);
            MainWindow = winUninstall;
            winUninstall.Closed += (_, _) => Shutdown(0);
            winUninstall.Show();
            return;
        }

        if (isSilent)
        {
            var existing = InstallerEngine.DetectExistingInstallation(customDir);
            var dir = customDir ?? existing?.InstallDir ?? InstallerEngine.DefaultInstallDir;
            var ok = await InstallerEngine.InstallAsync(dir, createDesktop: false, createStartMenu: true, progress: null);
            if (ok && autoRestart)
            {
                InstallerEngine.LaunchInstalledApp(dir);
            }
            Shutdown(ok ? 0 : 1);
            return;
        }

        var win = new SetupWindow(customDir ?? InstallerEngine.DefaultInstallDir);
        MainWindow = win;
        win.Closed += (_, _) => Shutdown(0);
        win.Show();
    }

    private static string? ParseDirArg(string[] args)
    {
        foreach (var arg in args)
        {
            if (arg.StartsWith("/DIR=", StringComparison.OrdinalIgnoreCase))
            {
                var val = arg[5..].Trim().Trim('"');
                if (!string.IsNullOrWhiteSpace(val)) return val;
            }
        }
        return null;
    }
}
