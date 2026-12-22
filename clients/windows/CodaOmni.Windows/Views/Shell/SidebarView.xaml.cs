// Windows 侧边导航栏控件后台逻辑：横向羽化声源滚轮惯性滑动与居中动画、羽化液态玻璃导航高亮、歌单新建与即时搜索。

using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class SidebarView : UserControl
{
    public event EventHandler? ImportAudioRequested;
    public event EventHandler? ToggleDesktopLyricsRequested;
    public event EventHandler<PlatformAccountItem>? PlatformLoginRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    private double _railAnimFrom;
    private double _railAnimTarget;
    private double _railAnimDurationMs = 340.0;
    private long _railAnimStartTicks;
    private bool _railAnimActive;

    public SidebarView()
    {
        InitializeComponent();
        AdaptiveContrast.ApplyToHost(PlaylistSyncHintCard, isBrightBackdrop: false);
        PlatformRailList.ItemContainerGenerator.StatusChanged += (_, _) =>
        {
            if (PlatformRailList.ItemContainerGenerator.Status == System.Windows.Controls.Primitives.GeneratorStatus.ContainersGenerated && Vm is not null)
            {
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
                    UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme));
            }
        };
        SidebarPlaylistGroupsList.ItemContainerGenerator.StatusChanged += (_, _) =>
        {
            if (SidebarPlaylistGroupsList.ItemContainerGenerator.Status == System.Windows.Controls.Primitives.GeneratorStatus.ContainersGenerated && Vm is not null)
            {
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
                    UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme));
            }
        };
        Unloaded += (_, _) => StopRailAnimation();
    }

    public void UpdateActiveHighlight(string activePage, string selectedPlatformId, bool isLightTheme)
    {
        var activeFg = CreateFrozenBrush(
            isLightTheme ? Color.FromArgb(0xF5, 0x10, 0x16, 0x24) : Color.FromArgb(0xFF, 0xFF, 0xFF, 0xFF));
        var inactiveFg = CreateFrozenBrush(
            isLightTheme ? Color.FromArgb(0xB4, 0x1D, 0x24, 0x33) : Color.FromArgb(0xAA, 0xFF, 0xFF, 0xFF));
        var neutralTone = isLightTheme ? CodaIconTone.InactiveLight : CodaIconTone.InactiveDark;
        var activeTone = isLightTheme ? CodaIconTone.ActiveLight : CodaIconTone.Active;

        void ApplyNav(Button btn, Image icon, string iconKey, bool selected)
        {
            ApplyUnifiedGlassState(btn, selected, isLightTheme);
            btn.Foreground = selected ? activeFg : inactiveFg;
            btn.FontWeight = selected ? FontWeights.SemiBold : FontWeights.Medium;
            icon.Source = CodaIconFactory.Get(iconKey, selected ? activeTone : neutralTone);
        }

        var discoverSelected = activePage == "search" && !(Vm?.IsShowingSearchResults ?? false);
        ApplyNav(BtnHome, IconHome, "home", activePage == "home");
        ApplyNav(BtnSearch, IconSearch, "explore", discoverSelected);
        ApplyNav(BtnCoverFlow, IconCoverFlow, "coverFlow", activePage == "coverflow");
        ApplyNav(BtnLyrics, IconLyrics, "nowPlaying", activePage == "lyrics");
        ApplyNav(BtnLiked, IconLiked, "liked", activePage == "liked");
        ApplyNav(BtnReport, IconReport, "report", activePage == "report");
        ApplyNav(BtnPlatforms, IconPlatforms, "platforms", activePage == "plugins");

        UpdatePlatformRailVisuals(selectedPlatformId, isLightTheme, activeFg, inactiveFg, activeTone, neutralTone);
        UpdatePlaylistItemHighlights(activePage, isLightTheme, activeFg, inactiveFg);
        UpdateSyncHintCardVisuals(isLightTheme);

        IconSearchInput.Source = CodaIconFactory.Get("search", neutralTone);
        IconLocalMusic.Source = CodaIconFactory.Get("localMusic", neutralTone);
        IconDesktopLyrics.Source = CodaIconFactory.Get("desktopLyrics", neutralTone);
    }

    /// 复用统一 AdaptiveContrast 组件驱动侧栏未登录引导卡与高对比连接按钮，杜绝白底白字。
    private void UpdateSyncHintCardVisuals(bool isLightTheme) =>
        AdaptiveContrast.ApplyToHost(PlaylistSyncHintCard, isLightTheme);

    private void UpdatePlatformRailVisuals(
        string selectedPlatformId,
        bool isLightTheme,
        Brush activeFg,
        Brush inactiveFg,
        CodaIconTone activeTone,
        CodaIconTone neutralTone)
    {
        var isAll = string.IsNullOrEmpty(selectedPlatformId) ||
                    string.Equals(selectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

        ApplyUnifiedGlassState(BtnRailAll, isAll, isLightTheme);
        BtnRailAll.Foreground = isAll ? activeFg : inactiveFg;
        BtnRailAll.Padding = isAll ? new Thickness(10, 0, 11, 0) : new Thickness(7, 0, 7, 0);
        BtnRailAll.Opacity = isAll ? 1.0 : 0.72;
        TxtRailAll.Visibility = isAll ? Visibility.Visible : Visibility.Collapsed;
        IconAllPlatforms.Source = CodaIconFactory.Get("allPlatforms", isAll ? activeTone : neutralTone);

        Button? activeBtn = isAll ? BtnRailAll : null;
        if (PlatformRailList is not null)
        {
            for (var i = 0; i < PlatformRailList.Items.Count; i++)
            {
                if (PlatformRailList.ItemContainerGenerator.ContainerFromIndex(i) is not ContentPresenter cp) continue;
                if (VisualTreeHelper.GetChildrenCount(cp) == 0 || VisualTreeHelper.GetChild(cp, 0) is not Button btn) continue;
                var item = PlatformRailList.Items[i] as PlatformAccountItem;
                var selected = item is not null &&
                               string.Equals(item.SourceId, selectedPlatformId, StringComparison.OrdinalIgnoreCase);
                ApplyUnifiedGlassState(btn, selected, isLightTheme);
                btn.Foreground = selected ? activeFg : inactiveFg;
                btn.Padding = selected ? new Thickness(8, 0, 10, 0) : new Thickness(6, 0, 6, 0);
                btn.Opacity = selected ? 1.0 : 0.80;
                if (FindVisualChildByName<TextBlock>(btn, "RailLabel") is { } label)
                {
                    label.Visibility = selected ? Visibility.Visible : Visibility.Collapsed;
                }
                if (selected) activeBtn = btn;
            }
        }

        if (activeBtn is not null)
        {
            var targetBtn = activeBtn;
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => CenterRailButton(targetBtn));
        }
    }

    private void UpdatePlaylistItemHighlights(
        string activePage,
        bool isLightTheme,
        Brush activeFg,
        Brush inactiveFg)
    {
        if (SidebarPlaylistGroupsList is null) return;
        var activeKey = Vm?.ActivePlaylist?.PlaylistKey;
        foreach (var btn in EnumerateVisualDescendants<Button>(SidebarPlaylistGroupsList))
        {
            if (btn.DataContext is not UserPlaylistItem item) continue;
            var selected = activePage == "playlist" &&
                           string.Equals(item.PlaylistKey, activeKey, StringComparison.OrdinalIgnoreCase);
            ApplyUnifiedGlassState(btn, selected, isLightTheme);
            btn.Foreground = selected ? activeFg : inactiveFg;
            btn.FontWeight = selected ? FontWeights.SemiBold : FontWeights.Medium;
        }
    }

    private static IEnumerable<T> EnumerateVisualDescendants<T>(DependencyObject root) where T : DependencyObject
    {
        var count = VisualTreeHelper.GetChildrenCount(root);
        for (var i = 0; i < count; i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed) yield return typed;
            foreach (var sub in EnumerateVisualDescendants<T>(child)) yield return sub;
        }
    }

    private void OnPlatformRailMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (PlatformRailScroll is null || PlatformRailScroll.ScrollableWidth <= 0.5) return;
        e.Handled = true;
        var currentTarget = _railAnimActive ? _railAnimTarget : PlatformRailScroll.HorizontalOffset;
        var step = -Math.Sign(e.Delta) * 76.0;
        var next = Math.Clamp(currentTarget + step, 0.0, PlatformRailScroll.ScrollableWidth);
        StartRailScrollAnimation(next, durationMs: 260.0);
    }

    private void CenterRailButton(Button btn)
    {
        if (PlatformRailScroll is null || PlatformRailScroll.ScrollableWidth <= 0.5 || !btn.IsLoaded) return;
        try
        {
            var pos = btn.TransformToAncestor(PlatformRailScroll).Transform(new Point(0, 0));
            var itemCenterInContent = PlatformRailScroll.HorizontalOffset + pos.X + btn.ActualWidth * 0.5;
            var desired = Math.Clamp(
                itemCenterInContent - PlatformRailScroll.ViewportWidth * 0.5,
                0.0,
                PlatformRailScroll.ScrollableWidth
            );
            if (Math.Abs(desired - PlatformRailScroll.HorizontalOffset) > 1.5)
            {
                StartRailScrollAnimation(desired, durationMs: 360.0);
            }
        }
        catch
        {
            // 忽略控件卸载或布局切换瞬间的坐标转换异常
        }
    }

    private void StartRailScrollAnimation(double targetOffset, double durationMs)
    {
        if (PlatformRailScroll is null) return;
        _railAnimFrom = PlatformRailScroll.HorizontalOffset;
        _railAnimTarget = targetOffset;
        _railAnimDurationMs = Math.Max(120.0, durationMs);
        _railAnimStartTicks = Stopwatch.GetTimestamp();
        if (!_railAnimActive)
        {
            _railAnimActive = true;
            CompositionTarget.Rendering += OnRailAnimationFrame;
        }
    }

    private void StopRailAnimation()
    {
        if (!_railAnimActive) return;
        _railAnimActive = false;
        CompositionTarget.Rendering -= OnRailAnimationFrame;
    }

    private void OnRailAnimationFrame(object? sender, EventArgs e)
    {
        if (PlatformRailScroll is null)
        {
            StopRailAnimation();
            return;
        }
        var elapsedMs = (Stopwatch.GetTimestamp() - _railAnimStartTicks) * 1000.0 / Stopwatch.Frequency;
        var t = Math.Clamp(elapsedMs / _railAnimDurationMs, 0.0, 1.0);
        // iOS 惯性减速曲线（EaseOutQuart）
        var eased = 1.0 - Math.Pow(1.0 - t, 4.0);
        var offset = _railAnimFrom + (_railAnimTarget - _railAnimFrom) * eased;
        PlatformRailScroll.ScrollToHorizontalOffset(offset);
        if (t >= 1.0)
        {
            PlatformRailScroll.ScrollToHorizontalOffset(_railAnimTarget);
            StopRailAnimation();
        }
    }

    private async void OnNavClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Tag: string page }) return;
        if (page == "home")
        {
            if (!string.Equals(Vm.SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase))
            {
                await Vm.SelectPlatformFilterAsync("aggregate");
                return;
            }
            Vm.ActivePage = "home";
            UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme);
            return;
        }
        if (page == "search")
        {
            Vm.OpenDiscoverView();
            UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme);
            return;
        }
        if (page == "liked")
        {
            Vm.OpenLikedView();
            return;
        }
        Vm.ActivePage = page;
    }

    public void FocusSearchBox()
    {
        SidebarSearchBox.Focus();
        SidebarSearchBox.SelectAll();
    }

    private async void OnSidebarSearchKeyDown(object sender, KeyEventArgs e)
    {
        if (Vm is null) return;
        if (e.Key == Key.Enter)
        {
            Vm.ActivePage = "search";
            await Vm.SearchAsync();
            return;
        }
        if (e.Key == Key.Escape && (!string.IsNullOrEmpty(Vm.SearchKeyword) || Vm.IsShowingSearchResults))
        {
            Vm.ClearSearch();
            e.Handled = true;
        }
    }

    private void OnClearSidebarSearchClick(object sender, RoutedEventArgs e)
    {
        Vm?.ClearSearch();
        SidebarSearchBox.Focus();
    }

    private async void OnSelectPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string sourceId } btn)
        {
            CenterRailButton(btn);
            await Vm.SelectPlatformFilterAsync(sourceId);
        }
    }

    private async void OnPlaylistItemClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem playlist })
        {
            await Vm.OpenPlaylistAsync(playlist);
        }
    }

    private void OnPlaylistGroupHeaderClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PlaylistGroupItem group })
        {
            Vm.TogglePlaylistGroupExpanded(group);
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
                UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme));
        }
    }

    private void OnOpenMyPlaylistsPageClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && Vm.UserPlaylists.Count > 0)
        {
            Vm.OpenHomeCollection("my-playlists");
        }
    }

    private async void OnSyncCloudPlaylistsClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        await Vm.RefreshCloudPlaylistsAsync();
        Vm.StatusMessage = "已刷新云端歌单";
    }

    private void OnToggleNewPlaylistClick(object sender, RoutedEventArgs e)
    {
        var open = NewPlaylistBar.Visibility != Visibility.Visible;
        NewPlaylistBar.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
        if (open)
        {
            NewPlaylistNameBox.Text = string.Empty;
            NewPlaylistNameBox.Focus();
        }
    }

    private async void OnConfirmNewPlaylistClick(object sender, RoutedEventArgs e) => await CreatePlaylistFromBoxAsync();

    private async void OnNewPlaylistKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter)
        {
            await CreatePlaylistFromBoxAsync();
        }
        else if (e.Key == Key.Escape)
        {
            NewPlaylistBar.Visibility = Visibility.Collapsed;
        }
    }

    private async Task CreatePlaylistFromBoxAsync()
    {
        if (Vm is null) return;
        var created = Vm.CreateLocalPlaylist(NewPlaylistNameBox.Text);
        if (created is not null)
        {
            NewPlaylistNameBox.Text = string.Empty;
            NewPlaylistBar.Visibility = Visibility.Collapsed;
            await Vm.OpenPlaylistAsync(created);
        }
    }

    private void OnImportAudioClick(object sender, RoutedEventArgs e) =>
        ImportAudioRequested?.Invoke(this, EventArgs.Empty);

    private void OnBrandHeaderMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        var win = Window.GetWindow(this);
        if (win is null) return;
        if (e.ClickCount == 2)
        {
            win.WindowState = win.WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
            return;
        }
        if (win.WindowState == WindowState.Maximized)
        {
            var pos = e.GetPosition(win);
            var screenPos = win.PointToScreen(pos);
            var dpi = VisualTreeHelper.GetDpi(win);
            var targetWidth = win.RestoreBounds.Width > 200 ? win.RestoreBounds.Width : 1300.0;
            var ratioX = Math.Clamp(pos.X / Math.Max(1.0, win.ActualWidth), 0.08, 0.30);
            win.WindowState = WindowState.Normal;
            win.Left = screenPos.X / dpi.DpiScaleX - targetWidth * ratioX;
            win.Top = Math.Max(0, screenPos.Y / dpi.DpiScaleY - 22.0);
        }
        try { win.DragMove(); } catch { }
    }

    private void OnToggleDesktopLyrics(object sender, RoutedEventArgs e) =>
        ToggleDesktopLyricsRequested?.Invoke(this, EventArgs.Empty);

    private async void OnSyncHintConnectClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        if (Vm.SelectedPlatformAccount is { LoggedIn: true, HasLibrary: true } loggedPlatform)
        {
            await Vm.SyncPlatformLibraryAsync(loggedPlatform);
            return;
        }
        if (Vm.SelectedPlatformAccount is { Supported: true, LoggedIn: false } platform)
        {
            PlatformLoginRequested?.Invoke(this, platform);
            return;
        }
        Vm.ActivePage = "plugins";
    }

    private static T? FindVisualChildByName<T>(DependencyObject root, string name) where T : FrameworkElement
    {
        var count = VisualTreeHelper.GetChildrenCount(root);
        for (var i = 0; i < count; i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed && typed.Name == name) return typed;
            var nested = FindVisualChildByName<T>(child, name);
            if (nested is not null) return nested;
        }
        return null;
    }

    /// 复用全应用统一 LiquidGlassSurface 组件驱动侧栏声源水滴与导航高亮，与悬浮播放条保持 100% 一致材质。
    private static void ApplyUnifiedGlassState(Button btn, bool active, bool light)
    {
        btn.Effect = null;
        btn.ApplyTemplate();
        if (btn.Template?.FindName("GlassBg", btn) is LiquidGlassSurface surface)
        {
            surface.IsLightTheme = light;
            surface.IsGlassActive = active;
        }
    }

    private static SolidColorBrush CreateFrozenBrush(Color c)
    {
        var b = new SolidColorBrush(c);
        b.Freeze();
        return b;
    }
}
