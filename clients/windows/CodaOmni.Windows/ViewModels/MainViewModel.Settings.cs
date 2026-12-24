// Windows 原生主视图模型设置与热更新分部：管理音质偏好、关于信息、GitHub Release 检测与静默热更新流程。

using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string _preferredQuality = "lossless";
    private string _closeBehavior = "ask";
    private double? _desktopLyricsCenterX;
    private double? _desktopLyricsTop;
    private string _updateStatusText = "当前版本 v0.1.14 · 点击「检查更新」获取最新发行版与热更新";
    private string _latestVersionLabel = "v0.1.14";
    private string _releaseNotesText = "Coda-Omni 是一款跨全平台纯净原生音乐客户端，采用 PolyForm Noncommercial 1.0.0 开源协议，坚持零 WebView、高性能与液态玻璃美学。";
    private string _releaseUrl = "https://github.com/Matrtex/Coda-Omni/releases";
    private string _updateAssetName = string.Empty;
    private string? _updateDigest;
    private string _updateAssetUrl = string.Empty;
    private bool _hasUpdateAvailable;
    private bool _isCheckingUpdate;
    private bool _isDownloadingUpdate;
    private double _updateDownloadPercent;

    /// 自动化演示/截屏模式临时抑制写入，避免覆盖用户真实偏好。
    public bool SuppressSettingsSave { get; set; }

    private void LoadPersistedSettings()
    {
        var saved = _library.LoadSettings();
        _isLightTheme = saved.IsLightTheme;
        _preferredQuality = saved.PreferredQuality;
        _closeBehavior = saved.CloseBehavior;
        _volume = saved.Volume;
        _volumeBeforeMute = _volume > 0.05 ? _volume : 0.85;
        _selectedPlatformId = saved.SelectedPlatformId;
        _desktopLyricsCenterX = saved.DesktopLyricsCenterX;
        _desktopLyricsTop = saved.DesktopLyricsTop;
        LoadLocalProxyFields(saved);
        _audio.Volume = _volume;
        _audio.LoopMode = saved.LoopMode switch
        {
            "one" => PlaybackLoopMode.RepeatOne,
            "shuffle" => PlaybackLoopMode.Shuffle,
            "none" => PlaybackLoopMode.Sequence,
            _ => PlaybackLoopMode.RepeatAll
        };
        OnPropertyChanged(nameof(LoopModeKey));
        OnPropertyChanged(nameof(LoopModeLabel));
        OnPropertyChanged(nameof(IsShuffleActive));
        OnPropertyChanged(nameof(IsRepeatActive));
    }

    internal void SavePersistedSettings()
    {
        if (SuppressSettingsSave) return;
        var loopStr = _audio.LoopMode switch
        {
            PlaybackLoopMode.RepeatOne => "one",
            PlaybackLoopMode.Shuffle => "shuffle",
            PlaybackLoopMode.Sequence => "none",
            _ => "all"
        };
        _library.SaveSettings(new WindowsAppSettings
        {
            IsLightTheme = _isLightTheme,
            PreferredQuality = _preferredQuality,
            CloseBehavior = _closeBehavior,
            Volume = _volume,
            LoopMode = loopStr,
            SelectedPlatformId = _selectedPlatformId,
            ProxyMode = _proxyMode,
            ProxyProtocol = _proxyProtocol,
            ProxyHost = _proxyHost,
            ProxyPort = int.TryParse(_proxyPortText, out var p) && p is > 0 and <= 65535 ? p : 7890,
            ProxyUsername = _proxyUsername,
            ProxyPassword = _proxyPassword,
            ProxyScope = _proxyScope,
            DesktopLyricsCenterX = _desktopLyricsCenterX,
            DesktopLyricsTop = _desktopLyricsTop
        });
    }

    public (double? CenterX, double? Top) GetDesktopLyricsPosition() =>
        (_desktopLyricsCenterX, _desktopLyricsTop);

    public void SaveDesktopLyricsPosition(double centerX, double top)
    {
        if (!double.IsFinite(centerX) || !double.IsFinite(top)) return;
        _desktopLyricsCenterX = Math.Round(centerX, 1);
        _desktopLyricsTop = Math.Round(top, 1);
        SavePersistedSettings();
    }

    public string AppVersionLabel
    {
        get
        {
            var ver = Assembly.GetExecutingAssembly().GetName().Version;
            return ver is not null ? $"{ver.Major}.{ver.Minor}.{Math.Max(0, ver.Build)}" : "0.1.14";
        }
    }

    public string InstallDirectoryLabel => AppContext.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar);

    public string CloseBehavior
    {
        get => _closeBehavior;
        set
        {
            var normalized = LocalLibraryService.NormalizeCloseBehavior(value);
            if (SetField(ref _closeBehavior, normalized))
            {
                OnPropertyChanged(nameof(CloseBehaviorLabel));
                SavePersistedSettings();
            }
        }
    }

    public string CloseBehaviorLabel => _closeBehavior switch
    {
        "minimize" => "点击关闭按钮时最小化到系统托盘，音乐在后台持续播放",
        "exit" => "点击关闭按钮时直接完全退出客户端与后台桥接",
        _ => "首次或每次点击关闭按钮时弹出液态玻璃选择窗"
    };

    public string PreferredQuality
    {
        get => _preferredQuality;
        set
        {
            if (SetField(ref _preferredQuality, value))
            {
                OnPropertyChanged(nameof(PreferredQualityLabel));
                SavePersistedSettings();
            }
        }
    }

    public string PreferredQualityLabel => CurrentTrackQualities
        .FirstOrDefault(option => option.Id.Equals(_preferredQuality, StringComparison.Ordinal))?.Label
        ?? _preferredQuality switch
    {
        "jymaster" => "超清母带 Master",
        "hires" => "Hi-Res 24bit",
        "lossless" => "无损 FLAC（自动降级）",
        "exhigh" or "high" => "极高 320 kbps",
        "higher" => "较高 192 kbps",
        "standard" => "标准 128 kbps",
        _ => FormatHelpers.FormatQualityLabel(_preferredQuality)
    };

    public string UpdateStatusText
    {
        get => _updateStatusText;
        private set => SetField(ref _updateStatusText, value);
    }

    public string LatestVersionLabel
    {
        get => _latestVersionLabel;
        private set => SetField(ref _latestVersionLabel, value);
    }

    public string ReleaseNotesText
    {
        get => _releaseNotesText;
        private set => SetField(ref _releaseNotesText, value);
    }

    public string ReleaseUrl
    {
        get => _releaseUrl;
        private set => SetField(ref _releaseUrl, value);
    }

    public bool HasUpdateAvailable
    {
        get => _hasUpdateAvailable;
        private set
        {
            if (SetField(ref _hasUpdateAvailable, value))
            {
                OnPropertyChanged(nameof(ApplyHotUpdateVisibility));
            }
        }
    }

    public bool IsCheckingUpdate
    {
        get => _isCheckingUpdate;
        private set => SetField(ref _isCheckingUpdate, value);
    }

    public bool IsDownloadingUpdate
    {
        get => _isDownloadingUpdate;
        private set
        {
            if (SetField(ref _isDownloadingUpdate, value))
            {
                OnPropertyChanged(nameof(UpdateProgressVisibility));
            }
        }
    }

    public double UpdateDownloadPercent
    {
        get => _updateDownloadPercent;
        private set => SetField(ref _updateDownloadPercent, value);
    }

    public Visibility ApplyHotUpdateVisibility => HasUpdateAvailable ? Visibility.Visible : Visibility.Collapsed;
    public Visibility UpdateProgressVisibility => IsDownloadingUpdate ? Visibility.Visible : Visibility.Collapsed;

    public async Task CheckForUpdatesAsync()
    {
        if (IsCheckingUpdate || IsDownloadingUpdate) return;
        IsCheckingUpdate = true;
        UpdateStatusText = "正在连接官方发行通道检查最新版本…";
        try
        {
            var res = await _bridge.Update.CheckUpdateAsync("windows", AppVersionLabel);
            LatestVersionLabel = $"v{res.LatestVersion}";
            ReleaseUrl = res.ReleaseUrl;
            if (!string.IsNullOrWhiteSpace(res.ReleaseNotes))
            {
                ReleaseNotesText = CleanReleaseNotes(res.ReleaseNotes);
            }
            _updateAssetName = res.AssetName;
            _updateAssetUrl = res.AssetUrl;
            _updateDigest = res.Digest;
            HasUpdateAvailable = res.HasUpdate;
            UpdateStatusText = res.Message;
            StatusMessage = res.Message;
        }
        finally
        {
            IsCheckingUpdate = false;
        }
    }

    public async Task HotRefreshRuntimeAsync()
    {
        UpdateStatusText = "正在热刷新内置多平台适配规则与网关配置…";
        var msg = await _bridge.Update.HotRefreshAsync();
        await RefreshPlatformAccountsAsync();
        await RefreshRecommendAsync();
        UpdateStatusText = msg;
        StatusMessage = msg;
    }

    public async Task ApplyHotUpdateAsync()
    {
        if (IsDownloadingUpdate || IsCheckingUpdate) return;
        if (string.IsNullOrWhiteSpace(_updateAssetUrl) || string.IsNullOrWhiteSpace(_updateAssetName)
            || _updateDigest?.Length != 64 || !Uri.TryCreate(BridgeUrl, UriKind.Absolute, out var url) || !url.IsLoopback)
        {
            OpenReleasePage();
            return;
        }

        IsDownloadingUpdate = true;
        UpdateDownloadPercent = 4;
        UpdateStatusText = $"正在下载热更新安装包 {_updateAssetName}…";
        try
        {
            var version = LatestVersionLabel.TrimStart('v', 'V');
            if (await DownloadAndLaunchAsync(_updateAssetName, _updateAssetUrl, version, _updateDigest)) return;
            if (!_updateAssetName.EndsWith(".codadelta", StringComparison.OrdinalIgnoreCase)) return;
            UpdateStatusText = "增量更新不可用，正在获取完整安装包…";
            var full = await _bridge.Update.CheckUpdateAsync("windows", AppVersionLabel, delta: false);
            if (full.HasUpdate && full.Digest?.Length == 64 && full.LatestVersion == version)
                await DownloadAndLaunchAsync(full.AssetName, full.AssetUrl, version, full.Digest);
            else
                UpdateStatusText = "请重新检查更新，或从发行页面下载完整安装包";
        }
        catch (Exception ex)
        {
            UpdateStatusText = $"自动更新未完成：{ex.Message}";
        }
        finally
        {
            IsDownloadingUpdate = false;
        }
    }

    private async Task<bool> DownloadAndLaunchAsync(string name, string url, string version, string digest)
    {
        var prefix = $"Coda-Omni-{version}-Windows-x64-";
        var isDelta = name.EndsWith(".codadelta", StringComparison.Ordinal);
        if (!name.StartsWith(prefix, StringComparison.Ordinal) || Path.GetFileName(name) != name ||
            (!isDelta && !name.EndsWith("Setup.exe", StringComparison.Ordinal)) ||
            url != $"https://github.com/Matrtex/Coda-Omni/releases/download/v{version}/{name}" ||
            !await _bridge.Update.StartDownloadAsync(url, name, version))
        {
            UpdateStatusText = "未能确认官方更新包，请重新检查更新";
            return false;
        }

        for (var i = 0; i < 900; i++)
        {
            await Task.Delay(350);
            var st = await _bridge.Update.GetDownloadStatusAsync();
            if (st is null) continue;
            if (st.AssetName != name || st.Version != version) break;
            UpdateDownloadPercent = Math.Max(4, st.Percent);
            UpdateStatusText = st.State == "downloading"
                ? $"正在下载{(isDelta ? "增量更新" : "完整安装包")}（{st.Percent:F0}%）…"
                : st.Message;
            if (st.State == "error") return false;
            if (st.State != "ready" || string.IsNullOrWhiteSpace(st.FilePath)) continue;

            var expected = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "CodaOmni", "bridge-data", "updates", Path.ChangeExtension(name, ".exe"));
            if (!string.Equals(expected, Path.GetFullPath(st.FilePath), StringComparison.OrdinalIgnoreCase)) break;
            await using var source = new FileStream(expected, FileMode.Open, FileAccess.Read, FileShare.Read,
                65536, FileOptions.Asynchronous | FileOptions.SequentialScan);
            var hash = Convert.ToHexString(await SHA256.HashDataAsync(source));
            if (!hash.Equals(digest, StringComparison.OrdinalIgnoreCase)) break;
            UpdateDownloadPercent = 100;
            UpdateStatusText = "更新包已校验，正在安装并重启…";
            var psi = new ProcessStartInfo(expected) { UseShellExecute = false };
            psi.ArgumentList.Add("/SILENT");
            psi.ArgumentList.Add("/RESTART");
            psi.ArgumentList.Add($"/DIR={InstallDirectoryLabel}");
            using var installer = Process.Start(psi);
            if (installer is null) break;
            Application.Current.Shutdown(0);
            return true;
        }
        UpdateStatusText = "下载超时或更新包校验失败，请重新检查更新";
        return false;
    }

    public void OpenReleasePage()
    {
        try
        {
            Process.Start(new ProcessStartInfo(ReleaseUrl) { UseShellExecute = true });
        }
        catch
        {
            // 忽略浏览器启动异常
        }
    }

    private static string CleanReleaseNotes(string raw)
    {
        var lines = raw.Replace("\r\n", "\n")
            .Split('\n')
            .Select(l => l.Trim())
            .Where(l => !string.IsNullOrEmpty(l))
            .Select(l =>
            {
                var s = l.TrimStart('#', ' ');
                if (s.StartsWith("- ", StringComparison.Ordinal)) s = "• " + s[2..];
                return s.Replace("**", "").Replace("`", "");
            })
            .Take(8);
        return string.Join("\n", lines);
    }
}
