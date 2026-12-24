// Windows 端音乐平台扩展、插件中心目录条目、品牌视觉标识与原生鉴权会话数据模型。

using System.ComponentModel;
using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Models;

public sealed class QrChannelItem
{
    public string Id { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
}

public sealed class PlatformAccountItem : INotifyPropertyChanged
{
    public string SourceId { get; init; } = string.Empty;
    public string PluginId { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string ShortName { get; init; } = string.Empty;
    public string Description { get; init; } = string.Empty;
    public string BrandColor { get; init; } = "#5E9EFF";
    public string Glyph { get; init; } = "♪";
    public string? IconUrl { get; init; }
    public int Order { get; init; } = 100;
    public bool BuiltIn { get; init; }
    public bool Enabled { get; init; } = true;
    public bool Supported { get; init; }
    public bool LoggedIn { get; init; }
    public bool SupportsQr { get; init; }
    public bool SupportsSms { get; init; }
    public bool SupportsPassword { get; init; }
    public bool SupportsLocalQuick { get; init; }
    public bool SupportsCookie { get; init; }
    public bool SupportsWebLogin { get; init; }
    internal string? AuthorizationBridgeUrl { get; init; }
    public string? WebLoginAuthorizeUrl { get; init; }
    public string? WebLoginUrl { get; init; }
    public string? WebLoginTitle { get; init; }
    public string? WebLoginHint { get; init; }
    public string? WebLoginExtractScript { get; init; }
    public string? WebLoginTokenLabel { get; init; }
    public string? CustomLoginButtonLabel { get; init; }
    public bool HasLibrary { get; init; }
    public string Nickname { get; init; } = string.Empty;
    public string? AvatarUrl { get; init; }
    public string MembershipLabel { get; init; } = string.Empty;
    public List<QrChannelItem> QrChannels { get; init; } = new();

    public string EffectivePluginId => string.IsNullOrWhiteSpace(PluginId) ? SourceId : PluginId;

    public string PluginVersionLabel { get; private set; } = "版本未知";
    public PluginRepoPluginItem? AvailableUpdate { get; private set; }
    public event PropertyChangedEventHandler? PropertyChanged;

    internal void SetInstalledPlugin(string? version, PluginRepoPluginItem? update)
    {
        var label = PluginRepoPluginItem.FormatVersion(version);
        if (update is not null) label += $" → {PluginRepoPluginItem.FormatVersion(update.Version)}";
        if (PluginVersionLabel != label)
        {
            PluginVersionLabel = label;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(PluginVersionLabel)));
        }
        if (AvailableUpdate == update) return;
        AvailableUpdate = update;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(AvailableUpdate)));
    }

    public Visibility HasAvatarVisibility =>
        LoggedIn && !string.IsNullOrWhiteSpace(AvatarUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility LogoVisibility =>
        !string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility FallbackGlyphVisibility =>
        string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Brush BrandBrush => ParseBrandBrush(BrandColor, 0xFF, Brushes.Crimson);

    public Brush BrandSoftBrush => ParseBrandBrush(BrandColor, 0x28, new SolidColorBrush(Color.FromArgb(0x28, 0x5E, 0x9E, 0xFF)));

    public string StatusBadge => !Enabled
        ? "已停用"
        : LoggedIn
            ? (string.IsNullOrWhiteSpace(MembershipLabel) ? "已登录" : $"已登录 · {MembershipLabel}")
            : "访客畅听";

    public string SubtitleText => LoggedIn
        ? $"当前账号：{(string.IsNullOrWhiteSpace(Nickname) ? "已认证听友" : Nickname)}"
        : (string.IsNullOrWhiteSpace(Description)
            ? "免登录即可浏览与播放该平台公开内容，也可登录账号同步歌单"
            : Description);

    public string AuthMethodsSummary
    {
        get
        {
            var parts = new List<string>();
            if (SupportsLocalQuick) parts.Add("本机快捷");
            if (SupportsQr)
            {
                parts.Add(QrChannels.Count > 1
                    ? string.Join(" / ", QrChannels.Select(c => c.Label))
                    : "官方扫码");
            }
            if (SupportsSms) parts.Add("手机验证码");
            if (SupportsPassword) parts.Add("密码登录");
            if (SupportsWebLogin)
            {
                parts.Add(string.IsNullOrWhiteSpace(WebLoginTitle) ? "官方登录页" : WebLoginTitle);
            }
            if (parts.Count == 0 && SupportsCookie) parts.Add("Cookie 凭据");
            return string.Join(" · ", parts);
        }
    }

    public Visibility HasAuthMethodsSummaryVisibility =>
        !string.IsNullOrWhiteSpace(AuthMethodsSummary) ? Visibility.Visible : Visibility.Collapsed;

    public string LoginButtonLabel
    {
        get
        {
            if (!string.IsNullOrWhiteSpace(CustomLoginButtonLabel)) return CustomLoginButtonLabel;
            if (SupportsQr && (SupportsSms || SupportsPassword)) return "扫码 / 手机登录";
            if (SupportsQr && QrChannels.Count > 1) return "扫码 / 快捷登录";
            if (SupportsWebLogin && !SupportsQr && !SupportsSms) return WebLoginTitle ?? "官方页面登录";
            if (SupportsQr) return "扫码登录";
            if (SupportsSms) return "验证码登录";
            return "登录账号";
        }
    }

    public string ToggleButtonLabel => Enabled ? "停用" : "启用";
    public string CompactLoginLabel => "登录";
    public double RowContentOpacity => Enabled ? 1.0 : 0.48;
    public Brush StatusDotBrush => !Enabled
        ? ParseBrandBrush("#9CA3AF", 0xCC, Brushes.Gray)
        : LoggedIn
            ? ParseBrandBrush("#34C759", 0xFF, Brushes.LimeGreen)
            : ParseBrandBrush("#9CA3AF", 0x99, Brushes.Gray);
    public string CompactStatusLine => !Enabled
        ? "已停用"
        : LoggedIn
            ? (string.IsNullOrWhiteSpace(Nickname) ? "已登录" : (string.IsNullOrWhiteSpace(MembershipLabel) ? Nickname : $"{Nickname} · {MembershipLabel}"))
            : "未登录 · 公开曲库可用";
    public Visibility ToggleBtnVisibility => Visibility.Visible;
    public Visibility UninstallBtnVisibility => !BuiltIn ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LoginBtnVisibility => Enabled && Supported && !LoggedIn ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SyncBtnVisibility => Enabled && LoggedIn && HasLibrary ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LogoutBtnVisibility => LoggedIn ? Visibility.Visible : Visibility.Collapsed;

    internal static Brush ParseBrandBrush(string? hex, byte alpha, Brush fallback)
    {
        try
        {
            if (string.IsNullOrWhiteSpace(hex)) return fallback;
            var c = (Color)ColorConverter.ConvertFromString(hex);
            var b = new SolidColorBrush(Color.FromArgb(alpha, c.R, c.G, c.B));
            b.Freeze();
            return b;
        }
        catch
        {
            return fallback;
        }
    }
}

public sealed class PluginRepoPluginItem : INotifyPropertyChanged
{
    private bool _selected = true;
    private bool _isDownloading;
    private string? _manifestVersion;
    private string _reportedVersion = string.Empty;
    private bool _reportedInstalled;
    private bool _reportedUpdate;

    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string ShortName { get; init; } = string.Empty;
    public string Version { get; init; } = string.Empty;
    public string InstalledVersion
    {
        get => _manifestVersion ?? _reportedVersion;
        init => _reportedVersion = value;
    }
    public string Description { get; init; } = string.Empty;
    public string BrandColor { get; init; } = "#5E9EFF";
    public string Glyph { get; init; } = "♪";
    public string? IconUrl { get; init; }
    public List<string> AuthBadges { get; init; } = new();
    public string Url { get; init; } = string.Empty;
    public string? Sha256 { get; init; }
    public bool Installed
    {
        get => _manifestVersion is not null || _reportedInstalled;
        init => _reportedInstalled = value;
    }
    public bool UpdateAvailable
    {
        get => _manifestVersion is null ? _reportedUpdate : IsNewer(Version, _manifestVersion);
        init => _reportedUpdate = value;
    }
    public bool Enabled { get; init; }

    internal static string FormatVersion(string? value) =>
        string.IsNullOrWhiteSpace(value) ? "版本未知" : $"v{value.Trim().TrimStart('v', 'V')}";

    // 本机清单和目录并行返回。清单优先，按桥接端的数字版本段比较以免旧缓存覆盖新版。
    internal void ApplyManifestVersion(string? version)
    {
        var local = string.IsNullOrWhiteSpace(version) ? null : version;
        if (local == _manifestVersion) return;
        _manifestVersion = local;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(string.Empty));
    }

    private static bool IsNewer(string remote, string local)
    {
        static string[] Core(string value) => value.Trim().TrimStart('v', 'V').Split(['-', '+'], 2)[0].Split('.');
        var target = Core(remote);
        var current = Core(local);
        for (var i = 0; i < Math.Max(target.Length, current.Length); i++)
        {
            if (!ulong.TryParse(target.ElementAtOrDefault(i) ?? "0", out var next) ||
                !ulong.TryParse(current.ElementAtOrDefault(i) ?? "0", out var previous)) return false;
            if (next != previous) return next > previous;
        }
        return false;
    }

    public bool IsDownloading
    {
        get => _isDownloading;
        set
        {
            if (_isDownloading == value) return;
            _isDownloading = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsDownloading)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(ActionLabel)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CompactActionLabel)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CanDownload)));
        }
    }

    public bool CanDownload => !_isDownloading;

    public string CompactActionLabel => _isDownloading
        ? "下载中"
        : UpdateAvailable
            ? "更新"
            : "获取";

    public string CompactSubtitle => string.IsNullOrWhiteSpace(Description)
        ? (AuthBadges.Count > 0 ? string.Join(" · ", AuthBadges) : "社区音乐平台扩展")
        : Description;

    public string ActionLabel => _isDownloading
        ? "下载中…"
        : UpdateAvailable
            ? $"更新 v{Version}"
            : Installed
                ? "已下载"
                : "点击下载";

    public string VersionBadge => Installed && UpdateAvailable
        ? $"{FormatVersion(InstalledVersion)} → {FormatVersion(Version)}"
        : FormatVersion(Version);

    public string AuthBadgesText => AuthBadges.Count > 0 ? string.Join(" · ", AuthBadges) : string.Empty;

    public Visibility HasAuthBadgesVisibility =>
        !string.IsNullOrWhiteSpace(AuthBadgesText) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility LogoVisibility =>
        !string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility FallbackGlyphVisibility =>
        string.IsNullOrWhiteSpace(IconUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Brush BrandBrush => PlatformAccountItem.ParseBrandBrush(BrandColor, 0xFF, Brushes.CornflowerBlue);

    public Brush BrandSoftBrush => PlatformAccountItem.ParseBrandBrush(
        BrandColor,
        0x28,
        new SolidColorBrush(Color.FromArgb(0x28, 0x5E, 0x9E, 0xFF))
    );

    public Visibility InstallBtnVisibility =>
        (!Installed || UpdateAvailable) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility InstalledBadgeVisibility =>
        (Installed && !UpdateAvailable) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility UninstallBtnVisibility =>
        Installed ? Visibility.Visible : Visibility.Collapsed;

    public bool Selected
    {
        get => _selected;
        set
        {
            if (_selected == value) return;
            _selected = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Selected)));
        }
    }

    public event PropertyChangedEventHandler? PropertyChanged;
}

public sealed record QrSessionPayload(string Key, string? Url, string? ImageBase64, string? Prompt);
public sealed record QrPollPayload(string Status, string? Nickname, string? Message);

public sealed class LocalQqAccountItem
{
    public string Uin { get; init; } = string.Empty;
    public string Nickname { get; init; } = string.Empty;
    public string AvatarUrl { get; init; } = string.Empty;
    public string MaskedUin => Uin.Length >= 5 ? $"{Uin[..2]}***{Uin[^2..]}" : Uin;
}

public sealed record LocalQqDetectPayload(
    bool Supported,
    bool ProtocolAvailable,
    string SessionToken,
    string Hint,
    List<LocalQqAccountItem> Accounts);
