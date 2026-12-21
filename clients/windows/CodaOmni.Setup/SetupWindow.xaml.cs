// Windows 原生安装向导窗口交互逻辑：自动检测已安装状态、切换全新安装/覆盖升级维护模式、内联卸载确认与进度反馈。

using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;

namespace CodaOmni.Setup;

public partial class SetupWindow : Window
{
    private ExistingInstallInfo? _existingInstall;
    private bool _busy;
    private bool _completed;
    private bool _optionsExpanded;

    public SetupWindow(string defaultDir, bool openUninstallPrompt = false, bool isPreviewCapture = false)
    {
        InitializeComponent();
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.A && (Keyboard.Modifiers & ModifierKeys.Control) == ModifierKeys.Control
                && Keyboard.FocusedElement is not System.Windows.Controls.Primitives.TextBoxBase)
            {
                e.Handled = true;
            }
        };
        SetupGrainLayer.Fill = CreateSubtleGrainBrush();
        TopVersionPill.Text = $"v{InstallerEngine.AppVersion} · Windows x64 原生";
        TxtInstallDir.Text = defaultDir;

        if (!isPreviewCapture)
        {
            _existingInstall = InstallerEngine.DetectExistingInstallation(defaultDir);
            if (_existingInstall is not null)
            {
                TxtInstallDir.Text = _existingInstall.InstallDir;
            }
            ApplyInstallModeState();
            if (openUninstallPrompt && _existingInstall is not null)
            {
                UninstallConfirmCard.Visibility = Visibility.Visible;
            }
        }
    }

    /// 供自动化视觉核验输出全新安装、已安装维护与展开自定义选项三张高分辨率预览图。
    public async Task CaptureDesignPreviewsAsync(string outDir)
    {
        _existingInstall = null;
        _optionsExpanded = false;
        ApplyInstallModeState();
        await CaptureWindowAsync(Path.Combine(outDir, "setup-fresh.png"));

        _optionsExpanded = true;
        ApplyOptionsDrawerState();
        await CaptureWindowAsync(Path.Combine(outDir, "setup-fresh-options.png"));

        _optionsExpanded = false;
        _existingInstall = new ExistingInstallInfo(
            InstallerEngine.DefaultInstallDir,
            InstallerEngine.AppVersion,
            DateTime.UtcNow,
            IsUpgradeAvailable: false);
        TxtInstallDir.Text = _existingInstall.InstallDir;
        ApplyInstallModeState();
        await CaptureWindowAsync(Path.Combine(outDir, "setup-installed.png"));
    }

    private async Task CaptureWindowAsync(string path)
    {
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateLayout();
        await Task.Delay(120);
        var dpi = VisualTreeHelper.GetDpi(CaptureRoot);
        var pxW = Math.Max(1, (int)Math.Round(CaptureRoot.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(CaptureRoot.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(CaptureRoot);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(rtb));
        using var fs = File.Create(path);
        encoder.Save(fs);
    }

    private void ApplyInstallModeState()
    {
        UninstallConfirmCard.Visibility = Visibility.Collapsed;
        ApplyOptionsDrawerState();
        UpdatePathSummary();

        if (_existingInstall is not null)
        {
            HeroTitle.Text = _existingInstall.IsUpgradeAvailable
                ? $"升级 Coda-Omni 至 v{InstallerEngine.AppVersion}"
                : "Coda-Omni 已安装";
            HeroSubtitle.Text = "您的个人歌单、偏好设置与登录状态将被安全保留，可一键覆盖更新或直接启动";
            InstalledBadgeBorder.Visibility = Visibility.Visible;
            InstalledBadgeText.Text = $"已安装 v{_existingInstall.InstalledVersion} · {_existingInstall.InstallDir}";

            FreshActionsPanel.Visibility = Visibility.Collapsed;
            MaintenanceActionsGrid.Visibility = Visibility.Visible;
            BtnUpdateRepair.Content = _existingInstall.IsUpgradeAvailable
                ? $"升级至 v{InstallerEngine.AppVersion}"
                : "覆盖更新 / 修复";
            BtnUninstallPrompt.Visibility = Visibility.Visible;
        }
        else
        {
            HeroTitle.Text = "安装 Coda-Omni";
            HeroSubtitle.Text = "全平台原生高性能音乐客户端 · 零 WebView";
            InstalledBadgeBorder.Visibility = Visibility.Collapsed;

            FreshActionsPanel.Visibility = Visibility.Visible;
            MaintenanceActionsGrid.Visibility = Visibility.Collapsed;
            BtnFreshInstall.Content = "立即安装 Coda-Omni";
            BtnUninstallPrompt.Visibility = Visibility.Collapsed;
        }
    }

    private void ApplyOptionsDrawerState()
    {
        CustomOptionsCard.Visibility = _optionsExpanded ? Visibility.Visible : Visibility.Collapsed;
        BtnToggleOptions.Content = _optionsExpanded ? "收起安装选项 ▴" : "自定义安装选项 ▾";
    }

    private void UpdatePathSummary()
    {
        var dir = TxtInstallDir.Text.Trim();
        PathSummaryText.Text = string.IsNullOrEmpty(dir) ? string.Empty : $"安装至 {dir}";
    }

    private void OnShellSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (ShellClippedHost.ActualWidth <= 1 || ShellClippedHost.ActualHeight <= 1) return;
        ShellClippedHost.Clip = CodaOmni.Windows.Services.IosSquircleGeometry.Create(
            ShellClippedHost.ActualWidth,
            ShellClippedHost.ActualHeight,
            24.0);
    }

    private void OnInstallDirTextChanged(object sender, TextChangedEventArgs e) => UpdatePathSummary();

    private void OnDragWindow(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left)
        {
            try { DragMove(); } catch { }
        }
    }

    private void OnCloseClick(object sender, RoutedEventArgs e)
    {
        if (!_busy) Close();
    }

    private void OnToggleOptionsClick(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        _optionsExpanded = !_optionsExpanded;
        ApplyOptionsDrawerState();
    }

    private void OnBrowseClick(object sender, RoutedEventArgs e)
    {
        var dlg = new OpenFolderDialog
        {
            Title = "选择 Coda-Omni 安装目录",
            InitialDirectory = Directory.Exists(TxtInstallDir.Text) ? TxtInstallDir.Text : InstallerEngine.DefaultInstallDir
        };
        if (dlg.ShowDialog() == true && !string.IsNullOrWhiteSpace(dlg.FolderName))
        {
            TxtInstallDir.Text = dlg.FolderName;
        }
    }

    private void OnLaunchInstalledClick(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        var dir = _existingInstall?.InstallDir ?? TxtInstallDir.Text.Trim();
        InstallerEngine.LaunchInstalledApp(dir);
        Close();
    }

    private void OnShowUninstallConfirmClick(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        UninstallConfirmCard.Visibility = UninstallConfirmCard.Visibility == Visibility.Visible
            ? Visibility.Collapsed
            : Visibility.Visible;
    }

    private void OnCancelUninstallClick(object sender, RoutedEventArgs e)
    {
        if (!_busy) UninstallConfirmCard.Visibility = Visibility.Collapsed;
    }

    private async void OnConfirmUninstallClick(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        var dir = _existingInstall?.InstallDir ?? TxtInstallDir.Text.Trim();
        UninstallConfirmCard.Visibility = Visibility.Collapsed;
        SetBusyState(true);
        ProgressCard.Visibility = Visibility.Visible;

        var progress = new Progress<(int Percent, string Status)>(p =>
        {
            InstallProgress.Value = p.Percent;
            PercentText.Text = $"{p.Percent}%";
            StatusText.Text = p.Status;
        });

        var ok = await InstallerEngine.UninstallAsync(dir, progress);
        SetBusyState(false);

        if (ok)
        {
            _existingInstall = null;
            _completed = false;
            ApplyInstallModeState();
            StatusText.Text = "已从本机干净卸载 Coda-Omni。如需重新使用，可随时点击上方按钮安装。";
            PercentText.Text = "完成";
        }
    }

    private async void OnInstallOrUpdateClick(object sender, RoutedEventArgs e)
    {
        if (_busy) return;
        var dir = TxtInstallDir.Text.Trim();
        if (string.IsNullOrWhiteSpace(dir)) return;

        if (_completed)
        {
            InstallerEngine.LaunchInstalledApp(dir);
            Close();
            return;
        }

        UninstallConfirmCard.Visibility = Visibility.Collapsed;
        SetBusyState(true);
        ProgressCard.Visibility = Visibility.Visible;

        var progress = new Progress<(int Percent, string Status)>(p =>
        {
            InstallProgress.Value = p.Percent;
            PercentText.Text = $"{p.Percent}%";
            StatusText.Text = p.Status;
        });

        var ok = await InstallerEngine.InstallAsync(
            dir,
            createDesktop: ChkDesktop.IsChecked == true,
            createStartMenu: ChkStartMenu.IsChecked == true,
            progress: progress);

        SetBusyState(false);
        if (ok)
        {
            _completed = true;
            _existingInstall = InstallerEngine.DetectExistingInstallation(dir)
                ?? new ExistingInstallInfo(dir, InstallerEngine.AppVersion, DateTime.UtcNow, false);
            if (ChkLaunch.IsChecked == true)
            {
                InstallerEngine.LaunchInstalledApp(dir);
                Close();
                return;
            }
            ApplyInstallModeState();
            StatusText.Text = "安装与更新已全部就绪，点击「直接打开应用」即可开始聆听。";
            PercentText.Text = "100%";
        }
        else
        {
            BtnFreshInstall.Content = "重试安装";
            BtnUpdateRepair.Content = "重试更新";
        }
    }

    private void SetBusyState(bool busy)
    {
        _busy = busy;
        BtnClose.IsEnabled = !busy;
        BtnFreshInstall.IsEnabled = !busy;
        BtnUpdateRepair.IsEnabled = !busy;
        BtnOpenInstalled.IsEnabled = !busy;
        BtnToggleOptions.IsEnabled = !busy;
        BtnUninstallPrompt.IsEnabled = !busy;
        BtnBrowse.IsEnabled = !busy;
        TxtInstallDir.IsEnabled = !busy;
        ChkDesktop.IsEnabled = !busy;
        ChkStartMenu.IsEnabled = !busy;
        ChkLaunch.IsEnabled = !busy;
    }

    private static ImageBrush CreateSubtleGrainBrush()
    {
        const int size = 128;
        var bmp = new WriteableBitmap(size, size, 96, 96, PixelFormats.Pbgra32, null);
        var pixels = new byte[size * size * 4];
        uint state = 0x5A17C93Du;
        for (var i = 0; i < size * size; i++)
        {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            var r1 = (byte)(state & 0xFF);
            var r2 = (byte)((state >> 8) & 0xFF);
            var centered = ((r1 + r2) >> 1) - 128;
            var lum = centered >= 0 ? (byte)245 : (byte)12;
            var alpha = (byte)Math.Clamp(Math.Abs(centered) * 1.1, 0, 150);
            var premul = (byte)((lum * alpha + 127) / 255);
            var o = i * 4;
            pixels[o] = premul;
            pixels[o + 1] = premul;
            pixels[o + 2] = premul;
            pixels[o + 3] = alpha;
        }
        bmp.WritePixels(new Int32Rect(0, 0, size, size), pixels, size * 4, 0);
        bmp.Freeze();

        var brush = new ImageBrush(bmp)
        {
            TileMode = TileMode.Tile,
            Stretch = Stretch.None,
            Viewport = new Rect(0, 0, size, size),
            ViewportUnits = BrushMappingMode.Absolute,
        };
        brush.Freeze();
        return brush;
    }
}
