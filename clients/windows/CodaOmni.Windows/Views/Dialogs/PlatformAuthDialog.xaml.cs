// Windows 原生平台账号登录弹窗后台逻辑：零 WebView，支持官方扫码、手机验证码倒计时、密码直连、本机 QQ/微信检测与官方页登录。

using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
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
    private readonly DispatcherTimer _smsCooldownTimer = new() { Interval = TimeSpan.FromSeconds(1) };
    private readonly List<Button> _channelButtons = new();
    private string _activeQrKey = string.Empty;
    private string? _selectedChannelId;
    private string _localQqSessionToken = string.Empty;
    private int _smsCooldownSeconds;
    private bool _isPolling;
    private BitmapImage? _currentQrBitmap;

    public string? LoggedInNickname { get; private set; }

    public PlatformAuthDialog(BridgeAuthClient client, PlatformAccountItem platform, bool lightTheme)
    {
        _client = client;
        _platform = platform;
        InitializeComponent();

        ConfigureHeaderAndTabs(platform);
        ConfigureWebLoginCopy(platform);

        if (platform.QrChannels.Count > 1)
        {
            _selectedChannelId = platform.QrChannels[0].Id;
            BuildChannelButtons(platform.QrChannels);
            ChannelPanel.Visibility = Visibility.Visible;
        }

        _pollTimer.Tick += async (_, _) => await PollQrAsync();
        _smsCooldownTimer.Tick += (_, _) => TickSmsCooldown();
        SourceInitialized += (_, _) => DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !lightTheme);
        Closed += async (_, _) =>
        {
            _pollTimer.Stop();
            _smsCooldownTimer.Stop();
            if (!string.IsNullOrEmpty(_activeQrKey))
            {
                await _client.CancelQrAsync(_platform.SourceId, _activeQrKey);
            }
        };

        if (platform.SupportsLocalQuick)
        {
            _ = DetectLocalDesktopClientsAsync();
        }

        var initialTab = ChooseInitialTab(platform);
        SwitchTab(initialTab);
    }

    private void ConfigureHeaderAndTabs(PlatformAccountItem p)
    {
        TitleText.Text = $"登录 {p.Name}";
        Title = $"登录 {p.Name} · Coda-Omni";
        SubtitleText.Text = !string.IsNullOrWhiteSpace(p.AuthMethodsSummary)
            ? $"支持 {p.AuthMethodsSummary}（凭据仅存本地）"
            : "凭据仅存储在本地 Bridge 沙盒中";

        BrandLogoImage.Visibility = Visibility.Collapsed;
        BrandFallbackBox.Visibility = Visibility.Visible;
        BrandFallbackBox.Background = p.BrandSoftBrush;
        BrandGlyphText.Text = p.Glyph;
        BrandGlyphText.Foreground = p.BrandBrush;
        if (!string.IsNullOrWhiteSpace(p.IconUrl))
        {
            _ = LoadBrandIconAsync(p.IconUrl);
        }

        BtnTabQr.Visibility = p.SupportsQr ? Visibility.Visible : Visibility.Collapsed;
        BtnTabSms.Visibility = p.SupportsSms ? Visibility.Visible : Visibility.Collapsed;
        BtnTabPassword.Visibility = p.SupportsPassword ? Visibility.Visible : Visibility.Collapsed;
        BtnTabWebLogin.Visibility = p.SupportsWebLogin ? Visibility.Visible : Visibility.Collapsed;
        BtnTabCookie.Visibility = p.SupportsCookie || (!p.SupportsQr && !p.SupportsSms && !p.SupportsPassword && !p.SupportsWebLogin)
            ? Visibility.Visible
            : Visibility.Collapsed;
    }

    private async Task LoadBrandIconAsync(string iconUrl)
    {
        var bmp = await ArtworkImageHelper.LoadBitmapAsync(iconUrl, 128);
        if (bmp is not null)
        {
            BrandLogoImage.Source = bmp;
            BrandLogoImage.Visibility = Visibility.Visible;
            BrandFallbackBox.Visibility = Visibility.Collapsed;
        }
    }

    private void ConfigureWebLoginCopy(PlatformAccountItem p)
    {
        var title = string.IsNullOrWhiteSpace(p.WebLoginTitle) ? "官方登录页" : p.WebLoginTitle;
        var tokenLabel = string.IsNullOrWhiteSpace(p.WebLoginTokenLabel) ? "登录 Cookie 或凭据" : p.WebLoginTokenLabel;
        BtnTabWebLogin.Content = title;
        WebLoginStep1Text.Text = $"1. 在系统浏览器中打开 {p.Name} 官方页面完成登录";
        WebLoginStep1Desc.Text = !string.IsNullOrWhiteSpace(p.WebLoginHint)
            ? p.WebLoginHint
            : "支持手机号、通行密钥、扫码与系统浏览器已保存账号的一键快捷授权。";
        BtnOpenOfficialLogin.Content = $"打开 {p.Name} 官方登录页";
        WebLoginStep2Text.Text = $"2. 登录后在浏览器控制台运行提取命令，将 {tokenLabel} 粘贴到下方";
        TxtWebToken.Tag = $"粘贴 {tokenLabel}...";
        BtnVerifyWebLogin.Content = $"验证并绑定 {p.Name} 账号";
    }

    private static string ChooseInitialTab(PlatformAccountItem p)
    {
        if (p.SupportsQr) return "qr";
        if (p.SupportsSms) return "sms";
        if (p.SupportsWebLogin) return "web";
        if (p.SupportsPassword) return "password";
        return "cookie";
    }

    private async Task DetectLocalDesktopClientsAsync()
    {
        var desktop = DesktopAuthDetector.DetectRunningApps();
        DesktopClientBanner.Visibility = Visibility.Visible;

        if (desktop.QqRunning || desktop.WeChatRunning)
        {
            DesktopStatusDot.Fill = new SolidColorBrush(Color.FromRgb(0x22, 0xC5, 0x5E));
            DesktopStatusTitle.Text = desktop.SummaryText;
        }
        else
        {
            DesktopStatusDot.Fill = new SolidColorBrush(Color.FromRgb(0x94, 0xA3, 0xB8));
            DesktopStatusTitle.Text = "未检测到本机运行中的桌面 QQ / 微信";
        }

        if (desktop.QqRunning)
        {
            DesktopStatusDesc.Text = "正在向本机 QQ 快捷登录协议查询已登录账号…";
            var detected = await _client.DetectLocalAccountsAsync(_platform.SourceId);
            _localQqSessionToken = detected.SessionToken;
            if (detected.Accounts.Count > 0)
            {
                LocalQqAccountsList.ItemsSource = detected.Accounts;
                LocalQqAccountsList.Visibility = Visibility.Visible;
                BtnDesktopQuickFallback.Visibility = Visibility.Collapsed;
                DesktopStatusDesc.Text = $"已识别 {detected.Accounts.Count} 个本机登录 QQ 账号，点击右侧「一键登录」直接授权";
            }
            else
            {
                LocalQqAccountsList.Visibility = Visibility.Collapsed;
                BtnDesktopQuickFallback.Visibility = Visibility.Visible;
                DesktopStatusDesc.Text = !string.IsNullOrWhiteSpace(detected.Hint)
                    ? detected.Hint
                    : "检测到桌面版 QQ 运行中；新版 QQNT 已关闭本地端口快捷接口，可直接扫码或点击右侧浏览器快捷授权。";
            }
        }
        else if (desktop.WeChatRunning)
        {
            BtnDesktopQuickFallback.Visibility = Visibility.Visible;
            DesktopStatusDesc.Text = "微信桌面端出于安全策略不开放免扫码接口，请切换到「微信扫码登录」扫码或复制二维码图片发送确认。";
        }
        else
        {
            BtnDesktopQuickFallback.Visibility = Visibility.Collapsed;
            DesktopStatusDesc.Text = "打开桌面版 QQ / 微信或使用手机端扫描下方二维码即可安全登录 QQ 音乐。";
        }
    }

    private async void OnLocalQqQuickLoginClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { DataContext: LocalQqAccountItem acc } btn) return;
        ErrorText.Text = string.Empty;
        try
        {
            btn.IsEnabled = false;
            btn.Content = "授权中…";
            LoggedInNickname = await _client.LocalQuickLoginAsync(_platform.SourceId, acc.Uin, _localQqSessionToken);
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            btn.IsEnabled = true;
            btn.Content = "一键登录";
        }
    }

    private void OnSwitchTab(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tab }) SwitchTab(tab);
    }

    private void OnHeaderMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        try { DragMove(); } catch { /* 忽略非按下态拖拽异常 */ }
    }

    private void OnCloseClick(object sender, RoutedEventArgs e) => Close();

    private void SwitchTab(string tab)
    {
        ErrorText.Text = string.Empty;
        PanelQr.Visibility = tab == "qr" ? Visibility.Visible : Visibility.Collapsed;
        PanelSms.Visibility = tab == "sms" ? Visibility.Visible : Visibility.Collapsed;
        PanelPassword.Visibility = tab == "password" ? Visibility.Visible : Visibility.Collapsed;
        PanelWebLogin.Visibility = tab == "web" ? Visibility.Visible : Visibility.Collapsed;
        PanelCookie.Visibility = tab == "cookie" ? Visibility.Visible : Visibility.Collapsed;

        var primary = (Style)FindResource("PrimaryPillButtonStyle");
        var glass = (Style)FindResource("GlassPillButtonStyle");
        BtnTabQr.Style = tab == "qr" ? primary : glass;
        BtnTabSms.Style = tab == "sms" ? primary : glass;
        BtnTabPassword.Style = tab == "password" ? primary : glass;
        BtnTabWebLogin.Style = tab == "web" ? primary : glass;
        BtnTabCookie.Style = tab == "cookie" ? primary : glass;

        if (tab == "qr") _ = RefreshQrAsync();
        else _pollTimer.Stop();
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
        if (PanelQr.Visibility == Visibility.Visible) _ = RefreshQrAsync();
    }

    private async void OnRefreshQrClick(object sender, RoutedEventArgs e) => await RefreshQrAsync();

    private void OnCopyQrImageClick(object sender, RoutedEventArgs e)
    {
        if (_currentQrBitmap is null)
        {
            ErrorText.Text = "二维码尚未就绪，请稍候再试";
            return;
        }
        try
        {
            Clipboard.SetImage(_currentQrBitmap);
            BtnCopyQrImage.Content = "已复制二维码";
        }
        catch (Exception ex)
        {
            ErrorText.Text = $"复制二维码失败：{ex.Message}";
        }
    }

    private async Task RefreshQrAsync()
    {
        _pollTimer.Stop();
        ErrorText.Text = string.Empty;
        BtnCopyQrImage.Content = "复制二维码图片";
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
                _currentQrBitmap = bmp;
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

    private void TickSmsCooldown()
    {
        _smsCooldownSeconds--;
        if (_smsCooldownSeconds <= 0)
        {
            _smsCooldownTimer.Stop();
            BtnSendSms.IsEnabled = true;
            BtnSendSms.Content = "重新获取";
        }
        else
        {
            BtnSendSms.Content = $"{_smsCooldownSeconds}s 后重发";
        }
    }

    private async void OnSendSmsClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        try
        {
            BtnSendSms.IsEnabled = false;
            BtnSendSms.Content = "发送中…";
            await _client.SendSmsCodeAsync(_platform.SourceId, TxtPhone.Text.Trim(), TxtCountryCode.Text.Trim());
            _smsCooldownSeconds = 60;
            BtnSendSms.Content = "60s 后重发";
            _smsCooldownTimer.Start();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            BtnSendSms.IsEnabled = true;
            BtnSendSms.Content = "获取验证码";
        }
    }

    private async void OnSmsLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        try
        {
            BtnSmsSubmit.IsEnabled = false;
            BtnSmsSubmit.Content = "正在验证登录…";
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
            BtnSmsSubmit.IsEnabled = true;
            BtnSmsSubmit.Content = "验证码登录";
        }
    }

    private void OnPasswordChanged(object sender, RoutedEventArgs e)
    {
        PasswordPlaceholder.Visibility = string.IsNullOrEmpty(TxtPassword.Password)
            ? Visibility.Visible
            : Visibility.Collapsed;
    }

    private async void OnPasswordLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        var phone = TxtPwdPhone.Text.Trim();
        var pwd = TxtPassword.Password;
        if (string.IsNullOrWhiteSpace(phone) || string.IsNullOrWhiteSpace(pwd))
        {
            ErrorText.Text = "请输入完整的手机号与密码";
            return;
        }
        try
        {
            BtnPasswordSubmit.IsEnabled = false;
            BtnPasswordSubmit.Content = "正在加密认证…";
            LoggedInNickname = await _client.PasswordLoginAsync(
                _platform.SourceId,
                phone,
                pwd,
                TxtPwdCountryCode.Text.Trim()
            );
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            BtnPasswordSubmit.IsEnabled = true;
            BtnPasswordSubmit.Content = "手机号密码登录";
        }
    }

    private void OnOpenOfficialLoginClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = string.Empty;
        var target = _platform.WebLoginUrl;
        if (string.IsNullOrWhiteSpace(target))
        {
            ErrorText.Text = "当前平台插件未提供官方登录页地址";
            return;
        }
        try
        {
            Process.Start(new ProcessStartInfo(target) { UseShellExecute = true });
        }
        catch (Exception ex)
        {
            ErrorText.Text = $"打开浏览器失败：{ex.Message}";
        }
    }

    private void OnCopyWebSnippetClick(object sender, RoutedEventArgs e)
    {
        var snippet = !string.IsNullOrWhiteSpace(_platform.WebLoginExtractScript)
            ? _platform.WebLoginExtractScript
            : "copy(document.cookie)";
        try
        {
            Clipboard.SetText(snippet);
            BtnCopyWebSnippet.Content = "已复制命令";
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
            ErrorText.Text = "请先在官方页面完成登录并将凭据粘贴到上方输入框";
            return;
        }
        try
        {
            BtnVerifyWebLogin.IsEnabled = false;
            BtnVerifyWebLogin.Content = "正在验证账号凭据…";
            LoggedInNickname = await _client.CookieLoginAsync(_platform.SourceId, token);
            DialogResult = true;
            Close();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            BtnVerifyWebLogin.IsEnabled = true;
            ConfigureWebLoginCopy(_platform);
        }
    }

    private void OnPasteCookieClick(object sender, RoutedEventArgs e)
    {
        try
        {
            if (Clipboard.ContainsText()) TxtCookie.Text = Clipboard.GetText().Trim();
        }
        catch
        {
            // 忽略剪贴板占用异常
        }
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

    public void PreviewSelectTab(string tab) => SwitchTab(tab);

    public async Task CapturePreviewAsync(string outputPath, int settleMs = 900)
    {
        await Task.Delay(settleMs);
        UpdateLayout();
        var w = Math.Max(1, (int)Math.Round(ActualWidth > 0 ? ActualWidth : Width));
        var h = Math.Max(1, (int)Math.Round(ActualHeight > 0 ? ActualHeight : Height));
        var rtb = new RenderTargetBitmap(w, h, 96, 96, PixelFormats.Pbgra32);
        rtb.Render(this);
        var enc = new PngBitmapEncoder();
        enc.Frames.Add(BitmapFrame.Create(rtb));
        await using var fs = File.Create(outputPath);
        enc.Save(fs);
    }
}
