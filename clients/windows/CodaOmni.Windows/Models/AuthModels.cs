// Windows 端音乐平台账号、品牌视觉标识、平台启停与扫码会话数据模型。

using System.ComponentModel;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CodaOmni.Windows.Models;

public sealed class QrChannelItem
{
    public string Id { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
}

public sealed class PlatformAccountItem
{
    public string SourceId { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string ShortName { get; init; } = string.Empty;
    public string Description { get; init; } = string.Empty;
    public string BrandColor { get; init; } = "#5E9EFF";
    public string Glyph { get; init; } = "♪";
    public bool BuiltIn { get; init; }
    public bool Enabled { get; init; } = true;
    public bool Supported { get; init; }
    public bool LoggedIn { get; init; }
    public bool SupportsQr { get; init; }
    public bool SupportsSms { get; init; }
    public bool SupportsCookie { get; init; }
    public bool SupportsWebLogin { get; init; }
    public string? WebLoginUrl { get; init; }
    public bool HasLibrary { get; init; }
    public string Nickname { get; init; } = string.Empty;
    public string? AvatarUrl { get; init; }
    public string MembershipLabel { get; init; } = string.Empty;
    public List<QrChannelItem> QrChannels { get; init; } = new();

    public Visibility HasAvatarVisibility =>
        LoggedIn && !string.IsNullOrWhiteSpace(AvatarUrl) ? Visibility.Visible : Visibility.Collapsed;

    private static readonly HashSet<string> BundledLogoIds = new(StringComparer.OrdinalIgnoreCase)
    {
        "netease", "qqmusic", "kugou", "kuwo", "qishui", "itunes", "bilibili"
    };

    private static readonly Dictionary<string, ImageSource> LogoCache = new(StringComparer.OrdinalIgnoreCase);

    public ImageSource? LogoImage
    {
        get
        {
            if (!BundledLogoIds.Contains(SourceId)) return null;
            if (LogoCache.TryGetValue(SourceId, out var cached)) return cached;
            try
            {
                var uri = new Uri($"pack://application:,,,/CodaOmni;component/Assets/Platforms/{SourceId.ToLowerInvariant()}.png", UriKind.Absolute);
                var bmp = new BitmapImage();
                bmp.BeginInit();
                bmp.CacheOption = BitmapCacheOption.OnLoad;
                bmp.DecodePixelWidth = 128;
                bmp.UriSource = uri;
                bmp.EndInit();
                bmp.Freeze();
                LogoCache[SourceId] = bmp;
                return bmp;
            }
            catch
            {
                return null;
            }
        }
    }

    public Visibility LogoVisibility => LogoImage is not null ? Visibility.Visible : Visibility.Collapsed;
    public Visibility FallbackGlyphVisibility => LogoImage is null ? Visibility.Visible : Visibility.Collapsed;

    public Brush BrandBrush
    {
        get
        {
            try
            {
                var c = (Color)ColorConverter.ConvertFromString(BrandColor);
                var b = new SolidColorBrush(c);
                b.Freeze();
                return b;
            }
            catch
            {
                return Brushes.Crimson;
            }
        }
    }

    public Brush BrandSoftBrush
    {
        get
        {
            try
            {
                var c = (Color)ColorConverter.ConvertFromString(BrandColor);
                var b = new SolidColorBrush(Color.FromArgb(0x28, c.R, c.G, c.B));
                b.Freeze();
                return b;
            }
            catch
            {
                return new SolidColorBrush(Color.FromArgb(0x28, 0x5E, 0x9E, 0xFF));
            }
        }
    }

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

    public string LoginButtonLabel => SupportsWebLogin
        ? (string.Equals(SourceId, "itunes", StringComparison.OrdinalIgnoreCase) ? "Apple 官方登录" : "官方页面登录")
        : (SupportsQr ? "扫码 / 账号登录" : "登录账号");
    public string ToggleButtonLabel => Enabled ? "已开启" : "已停用";
    public Visibility ToggleBtnVisibility => BuiltIn ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LoginBtnVisibility => Enabled && Supported && !LoggedIn ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SyncBtnVisibility => Enabled && LoggedIn && HasLibrary ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LogoutBtnVisibility => LoggedIn ? Visibility.Visible : Visibility.Collapsed;
}

public sealed class PluginRepoPluginItem : INotifyPropertyChanged
{
    private bool _selected = true;
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public string Version { get; init; } = string.Empty;
    public string Description { get; init; } = string.Empty;
    public string Url { get; init; } = string.Empty;
    public string? Sha256 { get; init; }
    public bool Installed { get; init; }

    public string ActionLabel => Installed ? "已接入" : "接入";
    public Visibility InstallBtnVisibility => Installed ? Visibility.Collapsed : Visibility.Visible;
    public Visibility InstalledBadgeVisibility => Installed ? Visibility.Visible : Visibility.Collapsed;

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
