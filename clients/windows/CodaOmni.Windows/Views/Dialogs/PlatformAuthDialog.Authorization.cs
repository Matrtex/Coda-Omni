// 按插件声明打开独立授权会话，绑定前再次核对当前音源、插件和授权地址。

using System.Diagnostics;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views;

public partial class PlatformAuthDialog
{
    private readonly string _dialogBridge;
    private readonly CancellationTokenSource _binding = new();

    private void ConfigureWebLoginCopy(PlatformAccountItem platform)
    {
        var entry = PluginAuthorization.Https(platform.WebLoginAuthorizeUrl);
        var fallback = PluginAuthorization.Https(platform.WebLoginUrl);
        DirectLoginPanel.Visibility = entry is null ? Visibility.Collapsed : Visibility.Visible;
        ManualLoginPanel.Visibility = entry is null ? Visibility.Visible : Visibility.Collapsed;
        BtnTabWebLogin.Content = platform.WebLoginTitle ?? "官方授权";
        AuthorizeOrigin.Text = entry is null ? "" : $"插件授权页  {PluginAuthorization.Origin(entry)}";
        BtnAuthorize.Content = $"授权登录 {platform.Name}";
        BtnAuthorize.IsEnabled = platform.Enabled && platform.Supported;
        BtnOpenOfficialLogin.Visibility = fallback is null ? Visibility.Collapsed : Visibility.Visible;
        BtnOpenOfficialLogin.Content = fallback is null ? "" : $"打开 {fallback.IdnHost}";
        var hint = platform.WebLoginHint ?? "";
        string[] obsolete = ["F12", "控制台", "执行命令", "提取命令", "开发者工具", "Console", "DevTools", "document.cookie"];
        WebLoginStep1Desc.Text = hint.Length > 0 && !obsolete.Any(s => hint.Contains(s, StringComparison.OrdinalIgnoreCase)) ? hint
            : $"可手动导入已有的{platform.WebLoginTokenLabel ?? "登录凭据"}。请勿在此输入账号密码。";
        TxtWebToken.ToolTip = platform.WebLoginTokenLabel ?? "已有登录凭据";
        BtnVerifyWebLogin.Content = $"验证并绑定 {platform.Name} 账号";
    }

    private void OnOpenOfficialLoginClick(object sender, RoutedEventArgs e)
    {
        var target = PluginAuthorization.Https(_platform.WebLoginUrl);
        if (target is null)
        {
            ErrorText.Text = "该插件未提供有效的 HTTPS 登录地址";
            return;
        }
        try { Process.Start(new ProcessStartInfo(target.AbsoluteUri) { UseShellExecute = true }); }
        catch { ErrorText.Text = "未能打开系统浏览器"; }
    }

    private void OnToggleManual(object sender, RoutedEventArgs e)
    {
        var show = ManualLoginPanel.Visibility != Visibility.Visible;
        ManualLoginPanel.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        BtnToggleManual.Content = show ? "收起手动登录" : "使用已有凭据";
        if (!show) TxtWebToken.Clear();
    }

    private async void OnAuthorizeClick(object sender, RoutedEventArgs e)
    {
        ErrorText.Text = "";
        if (PluginAuthorization.Https(_platform.WebLoginAuthorizeUrl) is not { } entry) return;
        if (_dialogBridge != _client.BaseUrl)
        {
            ErrorText.Text = "Bridge 已切换，请重新打开登录窗口";
            return;
        }
        try
        {
            var dialog = new PluginWebAuthWindow(new PluginAuthorization(entry)) { Owner = this };
            if (dialog.ShowDialog() != true || dialog.Credential is not { } credential)
            {
                ErrorText.Text = dialog.Error ?? "已取消授权，没有更改登录状态";
                return;
            }
            await BindCredentialAsync(credential, true);
        }
        catch { ErrorText.Text = "无法打开授权窗口，请检查系统网页运行时"; }
    }

    private async void OnVerifyWebLoginClick(object sender, RoutedEventArgs e)
    {
        var value = TxtWebToken.Password.Trim();
        TxtWebToken.Clear();
        if (value.Length == 0)
        {
            ErrorText.Text = "请填写已有凭据";
            return;
        }
        await BindCredentialAsync(value, false);
    }

    private async Task BindCredentialAsync(string credential, bool direct)
    {
        if (!IsVisible || !IsEnabled) return;
        IsEnabled = false;
        ErrorText.Text = "正在验证账号…";
        try
        {
            LoggedInNickname = direct
                ? await _client.BindAuthorizationAsync(_platform, credential, _binding.Token)
                : await _client.CookieLoginAsync(_platform.SourceId, credential, _dialogBridge, _binding.Token);
            if (IsVisible) DialogResult = true;
        }
        catch { ErrorText.Text = "平台未能验证授权，请检查账号和网络后重试"; }
        finally { IsEnabled = true; }
    }
}
