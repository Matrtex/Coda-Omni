// 插件授权专用临时窗口，只接收授权页主动回传的结果，不访问页面脚本或账号数据。

using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

namespace CodaOmni.Windows.Views;

public sealed class PluginWebAuthWindow : Window
{
    private readonly PluginAuthorization _request;
    private readonly WebView2 _browser = new();
    private readonly TextBlock _origin = new();
    private readonly DispatcherTimer _timeout = new() { Interval = PluginAuthorization.Lifetime };
    private readonly TaskCompletionSource _exited = new(TaskCreationOptions.RunContinuationsAsynchronously);
    private CoreWebView2Environment? _environment;
    private DirectoryInfo? _data;
    private Window? _popup;
    private bool _finished;
    private bool _closed;

    public string? Credential { get; private set; }
    public string? Error { get; private set; }

    public PluginWebAuthWindow(PluginAuthorization request)
    {
        _request = request;
        Title = "插件账号授权 · Coda-Omni";
        PrepareWindow(this, _browser, _origin, 680);
        _origin.Text = "正在启动临时授权会话…";
        _timeout.Tick += (_, _) => Finish(error: "授权超时，请重新登录");
        Loaded += OnLoaded;
    }

    private static void PrepareWindow(Window window, WebView2 browser, TextBlock origin, double width)
    {
        window.Width = Math.Min(width, SystemParameters.WorkArea.Width);
        window.Height = Math.Min(760, SystemParameters.WorkArea.Height);
        window.MinWidth = Math.Min(360, window.Width);
        window.MinHeight = Math.Min(400, window.Height);
        window.WindowStartupLocation = WindowStartupLocation.CenterOwner;
        window.ShowInTaskbar = false;
        window.Background = Brushes.White;
        // 站点信息始终由原生窗口展示，页面无法覆盖、改写或伪造此地址栏。
        var layout = new DockPanel();
        var header = new DockPanel { Background = new SolidColorBrush(Color.FromRgb(241, 245, 249)) };
        var cancel = new Button { Content = "关闭", Padding = new Thickness(14, 5, 14, 5), Margin = new Thickness(12) };
        cancel.Click += (_, _) => window.Close();
        DockPanel.SetDock(cancel, Dock.Right);
        header.Children.Add(cancel);
        origin.Foreground = new SolidColorBrush(Color.FromRgb(18, 44, 65));
        origin.FontSize = 14;
        origin.FontWeight = FontWeights.SemiBold;
        origin.Margin = new Thickness(18, 10, 0, 10);
        origin.VerticalAlignment = VerticalAlignment.Center;
        origin.TextWrapping = TextWrapping.Wrap;
        header.Children.Add(origin);
        DockPanel.SetDock(header, Dock.Top);
        layout.Children.Add(header);
        layout.Children.Add(browser);
        window.Content = layout;
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        Loaded -= OnLoaded;
        _timeout.Start();
        try
        {
            _data = Directory.CreateTempSubdirectory("CodaOmni-Auth-");
            var options = new CoreWebView2EnvironmentOptions { ExclusiveUserDataFolderAccess = true };
            var environment = await CoreWebView2Environment.CreateAsync(null, _data.FullName, options);
            if (_closed) return;
            if (!string.Equals(Path.TrimEndingDirectorySeparator(Path.GetFullPath(environment.UserDataFolder)),
                _data.FullName, StringComparison.OrdinalIgnoreCase))
                throw new InvalidOperationException();
            _environment = environment;
            environment.BrowserProcessExited += OnBrowserExited;
            var core = await InitializeAsync(_browser, environment);
            if (_closed) return;
            ConfigureNavigation(core, this, _origin);
            core.Navigate(_request.LaunchUrl);
        }
        catch (WebView2RuntimeNotFoundException)
        {
            Finish(error: "未找到系统网页运行时，请安装 Microsoft Edge WebView2 Runtime 后重试");
        }
        catch
        {
            Finish(error: "无法初始化临时授权窗口，请检查系统网页运行时或改用已有凭据");
        }
        finally
        {
            if (_environment is null) _exited.TrySetResult();
        }
    }

    private static async Task<CoreWebView2> InitializeAsync(WebView2 browser, CoreWebView2Environment environment)
    {
        var options = environment.CreateCoreWebView2ControllerOptions();
        options.ProfileName = "Authorization";
        options.IsInPrivateModeEnabled = true;
        await browser.EnsureCoreWebView2Async(environment, options);
        var core = browser.CoreWebView2;
        if (!core.Profile.IsInPrivateModeEnabled) throw new InvalidOperationException();
        browser.AllowExternalDrop = false;
        var settings = core.Settings;
        settings.AreDefaultContextMenusEnabled = false;
        settings.AreDefaultScriptDialogsEnabled = false;
        settings.AreDevToolsEnabled = false;
        settings.AreBrowserAcceleratorKeysEnabled = false;
        settings.AreHostObjectsAllowed = false;
        settings.IsWebMessageEnabled = false;
        settings.IsGeneralAutofillEnabled = false;
        settings.IsPasswordAutosaveEnabled = false;
        settings.IsBuiltInErrorPageEnabled = false;
        settings.IsStatusBarEnabled = false;
        return core;
    }

    private void ConfigureNavigation(CoreWebView2 core, Window window, TextBlock origin)
    {
        var main = window == this;
        core.DownloadStarting += (_, args) => { args.Cancel = true; args.Handled = true; };
        core.PermissionRequested += (_, args) => args.State = CoreWebView2PermissionState.Deny;
        core.BasicAuthenticationRequested += (_, args) => args.Cancel = true;
        core.ClientCertificateRequested += (_, args) => args.Cancel = true;
        core.ServerCertificateErrorDetected += (_, args) =>
        {
            args.Action = CoreWebView2ServerCertificateErrorAction.Cancel;
            Finish(error: "授权站点的安全证书无效，已停止登录");
        };
        core.FrameNavigationStarting += (_, args) =>
        {
            if (args.Uri is not ("about:blank" or "about:srcdoc") && PluginAuthorization.NavigationUri(args.Uri) is null)
                args.Cancel = true;
        };
        core.NavigationStarting += (_, args) =>
        {
            if (_finished || _closed) { args.Cancel = true; return; }
            if (main && args.Uri.StartsWith("codaomni-auth:", StringComparison.OrdinalIgnoreCase))
            {
                args.Cancel = true;
                if (!args.IsRedirected && _request.TryComplete(core.Source, args.Uri, out var value)) Finish(value);
                else Finish(error: "无法确认本次授权，请重新登录");
                return;
            }
            if (!main && args.Uri == "about:blank") return;
            if (PluginAuthorization.NavigationUri(args.Uri) is null || (main && !_request.IsEntryOrigin(args.Uri)))
            {
                args.Cancel = true;
                Finish(error: "已阻止离开插件授权页，请检查插件来源");
                return;
            }
            origin.Text = "正在连接授权站点…";
        };
        core.SourceChanged += (_, _) =>
        {
            if (_closed || _finished) return;
            origin.Text = PluginAuthorization.NavigationUri(core.Source) is { } current
                ? PluginAuthorization.Origin(current) : "正在等待授权站点…";
        };
        core.LaunchingExternalUriScheme += (_, args) => args.Cancel = true;
        core.NavigationCompleted += (_, args) =>
        {
            if (!args.IsSuccess && args.WebErrorStatus != CoreWebView2WebErrorStatus.OperationCanceled)
                Finish(error: "加载授权页失败，请检查网络后重试");
            else if (!_closed && !_finished && PluginAuthorization.NavigationUri(core.Source) is { } current)
                origin.Text = PluginAuthorization.Origin(current);
        };
        core.ProcessFailed += (_, args) =>
        {
            if (args.ProcessFailedKind is CoreWebView2ProcessFailedKind.BrowserProcessExited
                or CoreWebView2ProcessFailedKind.RenderProcessExited)
                Finish(error: "授权窗口意外退出，请重试");
        };
        core.NewWindowRequested += (_, args) =>
        {
            args.Handled = true;
            if (!main || _popup != null || _finished || _closed || !_request.IsEntryOrigin(core.Source)
                || args.OriginalSourceFrameInfo.FrameKind != CoreWebView2FrameKind.MainFrame
                || !_request.IsEntryOrigin(args.OriginalSourceFrameInfo.Source)
                || (args.Uri != "about:blank" && PluginAuthorization.NavigationUri(args.Uri) is null)) return;
            var deferral = args.GetDeferral();
            Dispatcher.InvokeAsync(() => OpenPopupAsync(args, deferral));
        };
        core.WindowCloseRequested += (_, _) =>
        {
            if (main) Finish();
            else Dispatcher.InvokeAsync(() => { if (window.IsVisible) window.Close(); });
        };
    }

    private async Task OpenPopupAsync(CoreWebView2NewWindowRequestedEventArgs args, CoreWebView2Deferral deferral)
    {
        try
        {
            if (_closed || _finished || _popup != null || _environment is null) return;
            var browser = new WebView2();
            var origin = new TextBlock { Text = "正在等待授权站点…" };
            var popup = new Window { Owner = this, Title = "验证账号 · Coda-Omni" };
            PrepareWindow(popup, browser, origin, 540);
            _popup = popup;
            popup.Closed += (_, _) =>
            {
                _popup = null;
                browser.Dispose();
            };
            popup.Show();
            // 使用同一临时配置并由浏览器建立 opener，保留标准的跨窗口授权消息。
            var core = await InitializeAsync(browser, _environment);
            if (_closed || _finished || _popup != popup) return;
            args.NewWindow = core;
            ConfigureNavigation(core, popup, origin);
        }
        catch
        {
            Finish(error: "无法打开账号验证窗口，请重新登录");
        }
        finally
        {
            try { deferral.Complete(); }
            catch { Finish(error: "账号验证窗口已关闭"); }
        }
    }

    private void Finish(string? value = null, string? error = null)
    {
        if (_closed || _finished) return;
        _finished = true;
        // 先退出浏览器事件回调，再结束模态窗口并释放控制器。
        Dispatcher.InvokeAsync(() =>
        {
            if (_closed) return;
            Credential = value;
            Error = error;
            DialogResult = value != null;
        });
    }

    protected override void OnClosed(EventArgs e)
    {
        _closed = true;
        _timeout.Stop();
        _popup?.Close();
        _browser.Dispose();
        if (_data is not null) _ = RemoveDataAsync(_data, _exited.Task);
        base.OnClosed(e);
    }

    private void OnBrowserExited(object? sender, CoreWebView2BrowserProcessExitedEventArgs args)
    {
        if (_environment != null) _environment.BrowserProcessExited -= OnBrowserExited;
        _exited.TrySetResult();
    }

    private static async Task RemoveDataAsync(DirectoryInfo data, Task exited)
    {
        // 等待独立浏览器进程退出后再清理临时目录，避免删除正在使用的文件。
        await Task.WhenAny(exited, Task.Delay(TimeSpan.FromSeconds(6))).ConfigureAwait(false);
        for (var attempt = 0; attempt < 8; attempt++)
        {
            try { data.Delete(recursive: true); return; }
            catch (DirectoryNotFoundException) { return; }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                await Task.Delay(300).ConfigureAwait(false);
            }
        }
    }
}
