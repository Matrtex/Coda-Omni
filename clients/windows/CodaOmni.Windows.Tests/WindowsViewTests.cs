// 在隔离的 WPF 调度器中验证播放请求、搜索页、主题资源和音乐平台目录。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using CodaOmni.Windows.ViewModels;
using CodaOmni.Windows.Views.Pages;
using CodaOmni.Windows.Views.Shell;

namespace CodaOmni.Windows.Tests;

internal static class WindowsViewTests
{
    public static Task<int> RunAsync()
    {
        var result = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var thread = new Thread(() =>
        {
            try
            {
                var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
                var count = 0;
                app.Startup += async (_, _) =>
                {
                    try
                    {
                        count = VerifySearchHub(app);
                        count += PlaylistExchangeTests.VerifyCoverFlowCoverRefresh();
                        count += await PlaybackQualityTests.RunAsync();
                        count += await PlatformCatalogTests.RunAsync();
                        count += await TrackSchedulingTests.RunAsync();
                    }
                    catch (Exception ex) { result.TrySetException(ex); }
                    finally
                    {
                        _ = app.Dispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle, new Action(app.Shutdown));
                    }
                };
                app.Run();
                result.TrySetResult(count);
            }
            catch (Exception ex) { result.TrySetException(ex); }
        }) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return result.Task.WaitAsync(TimeSpan.FromSeconds(30));
    }

    private static int VerifySearchHub(Application app)
    {
        var passed = 0;
        void Check(bool success, string message)
        {
            if (!success) throw new InvalidOperationException(message);
            passed++;
        }

        static ResourceDictionary Load(string name) => new()
        {
            Source = new Uri($"/CodaOmni;component/Styles/Coda{name}.xaml", UriKind.Relative)
        };

        var merged = app.Resources.MergedDictionaries;
        foreach (var name in new[] { "Theme", "Buttons", "ControlStyles", "Icons", "MotionStyles", "Templates" })
            merged.Add(Load(name));
        // 测试宿主没有自带图标，显式从客户端程序集加载侧栏使用的品牌资源。
        app.Resources["BrandMarkSource"] = new System.Windows.Media.Imaging.BitmapImage(
            new Uri("pack://application:,,,/CodaOmni;component/Assets/logo-mark-dark.png"));

        var vm = new MainViewModel { SuppressSettingsSave = true };
        vm.HotSearchKeywords.Add("测试热词");
        var page = new SearchHubView { DataContext = vm };
        var window = new Window { Content = page, ShowActivated = false, ShowInTaskbar = false };
        page.RaiseEvent(new RoutedEventArgs(FrameworkElement.LoadedEvent));
        var fade = (Border)page.FindName("TopWallFadeScrim");
        var pill = (IosSquircleBorder)page.FindName("SearchPillBorder");
        var scope = (IosSquircleBorder)page.FindName("ScopeSwitchBorder");
        var active = (Button)page.FindName("BtnScopeAll");
        var keywords = (ScrollViewer)page.FindName("HotKeywordsScrollViewer");
        Check(keywords.Visibility == Visibility.Collapsed, "浏览态有热词也不展开推荐");

        // 波纹会在 Loaded 回调之前取新帧，切换资源后立即检查，期间不得让出调度器。
        var light = Load("ThemeLight");
        foreach (var useLight in new[] { true, false })
        {
            vm.IsLightTheme = useLight;
            if (useLight) merged.Add(light);
            else merged.Remove(light);
            Check(fade.Background == app.FindResource("SearchHubFadeBrush"), "顶部渐变与波纹同步切换");
            Check(pill.Background == app.FindResource("SearchHubInputBrush"), "输入框底色同步切换");
            Check(scope.Background == app.FindResource("SearchHubScopeBrush"), "搜索范围底色同步切换");
            Check(active.Background == app.FindResource("SearchHubSelectedScopeBrush"), "当前搜索范围高亮同步切换");
        }

        // 复用实际编译的 WPF 样式，替换绑定源来模拟键盘焦点，避免抢占用户窗口。
        Visibility Probe(bool focused, string text, Visibility available)
        {
            var host = new Grid { DataContext = new { HasSearchHubHotKeywordsVisibility = available } };
            NameScope.SetNameScope(host, new NameScope());
            host.RegisterName("SearchHubInputBox", new { IsKeyboardFocused = focused, Text = text });
            var row = new ScrollViewer();
            host.Children.Add(row);
            row.Style = keywords.Style;
            return row.Visibility;
        }

        Check(Probe(false, "", Visibility.Visible) == Visibility.Collapsed, "失焦隐藏热搜");
        Check(Probe(true, "", Visibility.Visible) == Visibility.Visible, "聚焦空搜索框时显示热搜");
        Check(Probe(true, "关键词", Visibility.Visible) == Visibility.Collapsed, "输入后隐藏热搜");
        Check(Probe(true, "", Visibility.Collapsed) == Visibility.Collapsed, "资料库、结果态或无热词时保持隐藏");
        window.Close();
        return passed;
    }
}
