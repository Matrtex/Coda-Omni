// Windows 原生平台账号登录弹窗后台逻辑：零 WebView2，纯 WPF 原生渲染二维码 PNG 并自动轮询确认登录。

using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views;

public partial class PlatformAuthDialog : Window
{
    private readonly BridgeAuthClient _client;
    private readonly PlatformAccountItem _platform;
    private readonly DispatcherTimer _pollTimer = new() { Interval = TimeSpan.FromMilliseconds(1500) };
    private readonly List<Button> _channelButtons = new();
    private string _activeQrKey = string.Empty;
    private string? _selectedChannelId;
    private bool _isPolling;

    public string? LoggedInNickname { get; private set; }

    public PlatformAuthDialog(BridgeAuthClient client, PlatformAccountItem platform, bool lightTheme)
    {
        _client = client;
        _platform = platform;
        InitializeComponent();
        TitleText.Text = $"登录 {platform.Name}";
        Title = $"登录 {platform.Name} · Coda-Omni";

        var isApple = string.Equals(platform.SourceId, "itunes", StringComparison.OrdinalIgnoreCase);
        if (isApple)
        {
            SubtitleText.Text = "通过 Apple 官方页面登录您的 Apple ID，同步 iCloud 资料库歌单、专属推荐与官方同步歌词。";
            BtnTabWebLogin.Content = "Apple 官方登录";
        }

        BtnTabWebLogin.Visibility = platform.SupportsWebLogin ? Visibility.Visible : Visibility.Collapsed;
        BtnTabQr.Visibility = platform.SupportsQr ? Visibility.Visible : Visibility.Collapsed;
        BtnTabSms.Visibility = platform.SupportsSms ? Visibility.Visible : Visibility.Collapsed;
        BtnTabCookie.Visibility = (!platform.SupportsWebLogin && (platform.SupportsCookie || (!platform.SupportsQr && !platform.SupportsSms)))
            ? Visibility.Visible : Visibility.Collapsed;

        if (platform.QrChannels.Count > 1)
        {
            _selectedChannelId = platform.QrChannels[0].Id;
            BuildChannelButtons(platform.QrChannels);
            ChannelPanel.Visibility = Visibility.Visible;
        }

        _pollTimer.Tick += async (_, _) => await PollQrAsync();
        SourceInitialized += (_, _) => DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !lightTheme);
        Closed += async (_, _) =>
        {
            _pollTimer.Stop();
            if (!string.IsNullOrEmpty(_activeQrKey))
            {
                await _client.CancelQrAsync(_platform.SourceId, _activeQrKey);
            }
        };

        var initialTab = platform.SupportsWebLogin
            ? "web"
            : (platform.SupportsQr ? "qr" : (platform.SupportsSms ? "sms" : "cookie"));
        SwitchTab(initialTab);
    }

    private void OnSwitchTab(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tab }) SwitchTab(tab);
    }

    private void OnHeaderMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        try
        {
            DragMove();
        }
        catch
        {
            // 忽略非按下态拖拽异常
        }
    }

    private void OnCloseClick(object sender, RoutedEventArgs e) => Close();

    private void SwitchTab(string tab)
    {
        ErrorText.Text = string.Empty;
        PanelWebLogin.Visibility = tab == "web" ? Visibility.Visible : Visibility.Collapsed;
        PanelQr.Visibility = tab == "qr" ? Visibility.Visible : Visibility.Collapsed;
        PanelSms.Visibility = tab == "sms" ? Visibility.Visible : Visibility.Collapsed;
        PanelCookie.Visibility = tab == "cookie" ? Visibility.Visible : Visibility.Collapsed;

        var primary = (Style)FindResource("PrimaryPillButtonStyle");
        var glass = (Style)FindResource("GlassPillButtonStyle");
        BtnTabWebLogin.Style = tab == "web" ? primary : glass;
        BtnTabQr.Style = tab == "qr" ? primary : glass;
        BtnTabSms.Style = tab == "sms" ? primary : glass;
        BtnTabCookie.Style = tab == "cookie" ? primary : glass;

        if (tab == "qr")
        {
            _ = RefreshQrAsync();
        }
        else
        {
            _pollTimer.Stop();
        }
    }

    private void BuildChannelButtons(List<QrChannelItem> channels)
    {
        ChannelPillsPanel.Children.Clear();
        _channelButtons.Clear();
        foreach (var ch in channels)
        {
            var btn = new Button
            {
                Content = ch.Label,
                Tag = ch.Id,
                Padding = new Thickness(12, 5, 12, 5),
                FontSize = 12,
                Margin = new Thickness(0, 0, 8, 0),
            };
            btn.Click += OnChannelPillClick;
            _channelButtons.Add(btn);
            ChannelPillsPanel.Children.Add(btn);
        }
        UpdateChannelButtonStyles();
    }

    private void UpdateChannelButtonStyles()
    {
        var primary = (Style)FindResource("PrimaryPillButtonStyle");
        var glass = (Style)FindResource("GlassPillButtonStyle");
        foreach (var btn in _channelButtons)
        {
            var active = string.Equals(btn.Tag as string, _selectedChannelId, StringComparison.OrdinalIgnoreCase);
            btn.Style = active ? primary : glass;
        }
    }

    private void OnChannelPillClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        if (string.Equals(id, _selectedChannelId, StringComparison.OrdinalIgnoreCase)) return;
        _selectedChannelId = id;
        UpdateChannelButtonStyles();
        if (PanelQr.Visibility == Visibility.Visible)
        {
            _ = RefreshQrAsync();
        }
    }

    private async void OnRefreshQrClick(object sender, RoutedEventArgs e) => await RefreshQrAsync();

    private async Task RefreshQrAsync()
    {
        _pollTimer.Stop();
        ErrorText.Text = string.Empty;
        QrStatusText.Text = "正在生成二维码…";
        try
        {
            if (!string.IsNullOrEmpty(_activeQrKey))
            {
                await _client.CancelQrAsync(_platform.SourceId, _activeQrKey);
                _activeQrKey = string.Empty;
            }
            var res = await _client.CreateQrAsync(_platform.SourceId, _selectedChannelId);
            _activeQrKey = res.Key;
            QrStatusText.Text = string.IsNullOrWhiteSpace(res.Prompt)
                ? "请打开手机客户端扫描二维码并确认登录"
                : res.Prompt;

            if (!string.IsNullOrWhiteSpace(res.ImageBase64))
            {
                var bytes = Convert.FromBase64String(res.ImageBase64);
                var bmp = new BitmapImage();
                using var ms = new MemoryStream(bytes);
                bmp.BeginInit();
                bmp.CacheOption = BitmapCacheOption.OnLoad;
                bmp.StreamSource = ms;
                bmp.EndInit();
                bmp.Freeze();
                QrImage.Source = bmp;
            }
            if (!string.IsNullOrEmpty(_activeQrKey)) _pollTimer.Start();
        }
        catch (Exception ex)
        {
            QrStatusText.Text = "生成二维码失败";
            ErrorText.Text = ex.Message;
        }
    }

    private async Task PollQrAsync()
    {
        if (string.IsNullOrEmpty(_activeQrKey) || _isPolling) return;
        _isPolling = true;
        try
        {
            var poll = await _client.PollQrAsync(_platform.SourceId, _activeQrKey);
            if (poll.Status == "scanned")
            {
                QrStatusText.Text = poll.Message ?? "已扫码，请在手机端点击确认";
            }
            else if (poll.Status == "expired")
            {
                _pollTimer.Stop();
                QrStatusText.Text = poll.Message ?? "二维码已过期，请点击下方按钮重新生成";
            }
            else if (poll.Status == "confirmed")
            {
                _pollTimer.Stop();
                _activeQrKey = string.Empty;
                LoggedInNickname = poll.Nickname;
                DialogResult = true;
                Close();
            }
            else if (poll.Status == "error")
            {
                ErrorText.Text = poll.Message ?? "扫码状态异常";
            }
        }
        catch
        {
            // 忽略单次轮询网络抖动
        }
        finally
        {
            _isPolling = false;
        }
    }

    private async void OnSendSmsClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        try
        {
            BtnSendSms.IsEnabled = false;
            await _client.SendSmsCodeAsync(_platform.SourceId, TxtPhone.Text.Trim(), TxtCountryCode.Text.Trim());
            BtnSendSms.Content = "已发送";
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            BtnSendSms.IsEnabled = true;
        }
    }

    private async void OnSmsLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        try
        {
            LoggedInNickname = await _client.SmsLoginAsync(
                _platform.SourceId,
                TxtPhone.Text.Trim(),
                TxtSmsCode.Text.Trim(),
                TxtCountryCode.Text.Trim()
            );
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
        }
    }

    private void OnOpenOfficialLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        var target = string.IsNullOrWhiteSpace(_platform.WebLoginUrl)
            ? "https://music.apple.com/cn/login"
            : _platform.WebLoginUrl;
        try
        {
            Process.Start(new ProcessStartInfo(target) { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            ErrorText.Text = $"打开浏览器失败：{ex.Message}";
        }
    }

    private void OnCopyAppleSnippetClick(object sender, RoutedEventArgs e)
    {
        const string snippet = "copy(document.cookie.match(/media-user-token=([^;]+)/)?.[1] || '')";
        try
        {
            Clipboard.SetText(snippet);
            BtnCopyAppleSnippet.Content = "已复制命令";
        }
        catch (Exception ex)
        {
            ErrorText.Text = $"复制失败：{ex.Message}";
        }
    }

    private async void OnVerifyWebLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        var token = TxtWebToken.Text.Trim();
        if (string.IsNullOrWhiteSpace(token))
        {
            ErrorText.Text = "请先在 Apple 官方页面完成登录并粘贴 media-user-token 令牌";
            return;
        }
        try
        {
            BtnVerifyWebLogin.IsEnabled = false;
            BtnVerifyWebLogin.Content = "正在验证 Apple Music 账号…";
            LoggedInNickname = await _client.CookieLoginAsync(_platform.SourceId, token);
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            BtnVerifyWebLogin.IsEnabled = true;
            BtnVerifyWebLogin.Content = "验证并同步 Apple Music 资料库";
        }
    }

    public async Task CapturePreviewAsync(string outputPath, int settleMs = 900)
    {
        await Task.Delay(settleMs);
        UpdateLayout();
        var w = Math.Max(1, (int)Math.Round(ActualWidth > 0 ? ActualWidth : Width));
        var h = Math.Max(1, (int)Math.Round(ActualHeight > 0 ? ActualHeight : Height));
        var rtb = new RenderTargetBitmap(w, h, 96, 96, System.Windows.Media.PixelFormats.Pbgra32);
        rtb.Render(this);
        var enc = new PngBitmapEncoder();
        enc.Frames.Add(BitmapFrame.Create(rtb));
        await using var fs = File.Create(outputPath);
        enc.Save(fs);
    }

    private async void OnCookieLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        try
        {
            LoggedInNickname = await _client.CookieLoginAsync(_platform.SourceId, TxtCookie.Text.Trim());
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
        }
    }
}
