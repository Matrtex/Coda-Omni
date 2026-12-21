// Windows 端音乐平台账号、云端目录项与扫码会话数据模型。

using System.ComponentModel;
using System.Windows;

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
    public bool Supported { get; init; }
    public bool LoggedIn { get; init; }
    public bool SupportsQr { get; init; }
    public bool SupportsSms { get; init; }
    public bool SupportsCookie { get; init; }
    public bool HasLibrary { get; init; }
    public string Nickname { get; init; } = string.Empty;
    public string MembershipLabel { get; init; } = string.Empty;
    public List<QrChannelItem> QrChannels { get; init; } = new();

    public string StatusBadge => LoggedIn
        ? (string.IsNullOrWhiteSpace(MembershipLabel) ? "已登录" : $"已登录 · {MembershipLabel}")
        : "访客音源已就绪";

    public string SubtitleText => LoggedIn
        ? $"当前账号：{(string.IsNullOrWhiteSpace(Nickname) ? "已认证听友" : Nickname)}"
        : "无需登录即可浏览与播放该平台访客音源，也可扫码登录同步歌单";

    public string LoginButtonLabel => SupportsQr ? "扫码 / 账号登录" : "登录账号";
    public Visibility LoginBtnVisibility => Supported && !LoggedIn ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SyncBtnVisibility => LoggedIn && HasLibrary ? Visibility.Visible : Visibility.Collapsed;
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
