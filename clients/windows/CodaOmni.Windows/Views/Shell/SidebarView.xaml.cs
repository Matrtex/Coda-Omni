// Windows 侧边导航栏控件后台逻辑：Apple 极简声源选择器与液态玻璃浮层菜单、统一液态玻璃导航高亮、歌单新建与即时搜索。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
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
    private int _popoverAnimGen;
    public bool IsSourcePopoverOpen { get; private set; }

    public SidebarView()
    {
        InitializeComponent();
        AdaptiveContrast.ApplyToHost(PlaylistSyncHintCard, isBrightBackdrop: false);
        SourcePopoverList.ItemContainerGenerator.StatusChanged += (_, _) =>
        {
            if (SourcePopoverList.ItemContainerGenerator.Status == System.Windows.Controls.Primitives.GeneratorStatus.ContainersGenerated && Vm is not null)
            {
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
                    UpdateSourceSelectorVisuals(Vm.SelectedPlatformId, Vm.IsLightTheme));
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
        Loaded += (_, _) => Dispatcher.BeginInvoke(DispatcherPriority.Loaded, SyncLiquidGlassBackdrops);
        BtnSourcePicker.SizeChanged += (_, _) => SyncLiquidGlassBackdrops();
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

        ApplyNav(BtnSearchNav, IconSearchNav, "search", activePage == "search");
        ApplyNav(BtnHome, IconHome, "home", activePage == "home");
        ApplyNav(BtnSearch, IconSearch, "explore", activePage == "discover");
        ApplyNav(BtnCoverFlow, IconCoverFlow, "coverFlow", activePage == "coverflow");
        ApplyNav(BtnLyrics, IconLyrics, "nowPlaying", activePage == "lyrics");
        ApplyNav(BtnLiked, IconLiked, "liked", activePage == "liked");
        ApplyNav(BtnReport, IconReport, "report", activePage == "report");
        ApplyNav(BtnPlatforms, IconPlatforms, "platforms", activePage == "plugins");

        UpdateSourceSelectorVisuals(selectedPlatformId, isLightTheme);
        UpdatePlaylistItemHighlights(activePage, isLightTheme, activeFg, inactiveFg);
        UpdateSyncHintCardVisuals(isLightTheme);
        FilmGrainHelper.ApplyPosterCanvas(SidebarPosterGrainLayer, isLightTheme, isSidebar: true);

        IconLocalMusic.Source = CodaIconFactory.Get("localMusic", neutralTone);
        IconDesktopLyrics.Source = CodaIconFactory.Get("desktopLyrics", neutralTone);
    }

    /// 复用统一 AdaptiveContrast 组件驱动侧栏未登录引导卡与高对比连接按钮，杜绝白底白字。
    private void UpdateSyncHintCardVisuals(bool isLightTheme) =>
        AdaptiveContrast.ApplyToHost(PlaylistSyncHintCard, isLightTheme);

    private void UpdateSourceSelectorVisuals(string selectedPlatformId, bool isLightTheme)
    {
        var spec = LiquidGlassMaterial.GetSpec(isLightTheme);
        var activeFg = spec.ForegroundInkBrush;
        var inactiveFg = CreateFrozenBrush(
            isLightTheme ? Color.FromArgb(0xB4, 0x1D, 0x24, 0x33) : Color.FromArgb(0xAA, 0xFF, 0xFF, 0xFF));
        var activeTone = isLightTheme ? CodaIconTone.ActiveLight : CodaIconTone.Active;
        var neutralTone = isLightTheme ? CodaIconTone.InactiveLight : CodaIconTone.InactiveDark;
        var isAll = string.IsNullOrEmpty(selectedPlatformId) ||
                    string.Equals(selectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

        ApplyUnifiedGlassState(BtnSourcePicker, active: true, isLightTheme);
        IconAllPlatforms.Source = CodaIconFactory.Get("allPlatforms", activeTone);

        SourcePopoverGlass.IsLightTheme = isLightTheme;
        SourcePopoverTitle.Foreground = spec.SecondaryInkBrush;
        SyncLiquidGlassBackdrops();

        var selectedRowBrush = CreateFrozenBrush(
            isLightTheme ? Color.FromArgb(0x16, 0x0F, 0x17, 0x2A) : Color.FromArgb(0x18, 0xFF, 0xFF, 0xFF));

        ApplyPopoverRowSelection(BtnPopoverAll, isAll, selectedRowBrush);
        BtnPopoverAll.Foreground = isAll ? activeFg : inactiveFg;
        BtnPopoverAll.FontWeight = isAll ? FontWeights.SemiBold : FontWeights.Medium;
        IconPopoverAll.Source = CodaIconFactory.Get("allPlatforms", isAll ? activeTone : neutralTone);
        ChkPopoverAll.Stroke = activeFg;
        ChkPopoverAll.Visibility = isAll ? Visibility.Visible : Visibility.Collapsed;

        if (SourcePopoverList is null) return;
        for (var i = 0; i < SourcePopoverList.Items.Count; i++)
        {
            if (SourcePopoverList.ItemContainerGenerator.ContainerFromIndex(i) is not ContentPresenter cp) continue;
            if (VisualTreeHelper.GetChildrenCount(cp) == 0 || VisualTreeHelper.GetChild(cp, 0) is not Button btn) continue;
            var item = SourcePopoverList.Items[i] as PlatformAccountItem;
            var selected = item is not null &&
                           string.Equals(item.SourceId, selectedPlatformId, StringComparison.OrdinalIgnoreCase);
            ApplyPopoverRowSelection(btn, selected, selectedRowBrush);
            btn.Foreground = selected ? activeFg : inactiveFg;
            btn.FontWeight = selected ? FontWeights.SemiBold : FontWeights.Medium;
            if (FindVisualChildByName<Path>(btn, "RowCheck") is { } check)
            {
                check.Stroke = activeFg;
                check.Visibility = selected ? Visibility.Visible : Visibility.Collapsed;
            }
        }
    }

    private static void ApplyPopoverRowSelection(Button btn, bool selected, Brush selectedBrush)
    {
        btn.ApplyTemplate();
        if (btn.Template?.FindName("RowSelectedBg", btn) is Border bg)
        {
            bg.Background = selected ? selectedBrush : Brushes.Transparent;
        }
    }

    /// 将声源胶囊与内嵌液态玻璃面板的实时 GPU 折射背景同步至侧栏景深源（与底部悬浮播放胶囊 100% 同款光学引擎）。
    public void SyncLiquidGlassBackdrops()
    {
        if (SidebarSurfaceBg is not null && BtnSourcePicker.Template?.FindName("GlassBg", BtnSourcePicker) is LiquidGlassSurface pickerGlass)
        {
            pickerGlass.SyncBackdrop(SidebarSurfaceBg);
        }
        if (SidebarBackdropSource is not null && IsSourcePopoverOpen && SourcePopoverOverlay.Visibility == Visibility.Visible)
        {
            SourcePopoverGlass.SyncBackdrop(SidebarBackdropSource);
        }
    }

    public void CloseSourcePopover(bool instant = false)
    {
        if (!IsSourcePopoverOpen && SourcePopoverOverlay.Visibility != Visibility.Visible) return;
        IsSourcePopoverOpen = false;
        var gen = ++_popoverAnimGen;
        if (instant)
        {
            SourcePopoverGlass.SuspendBackdropSync = false;
            SourcePopoverCard.BeginAnimation(OpacityProperty, null);
            SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            SourcePopoverTranslate.BeginAnimation(TranslateTransform.YProperty, null);
            SourcePopoverCard.Opacity = 0.0;
            SourcePopoverOverlay.Visibility = Visibility.Collapsed;
            return;
        }
        SourcePopoverGlass.SuspendBackdropSync = true;
        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var fadeOut = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(150)) { EasingFunction = ease };
        fadeOut.Completed += (_, _) =>
        {
            if (_popoverAnimGen == gen && !IsSourcePopoverOpen)
            {
                SourcePopoverOverlay.Visibility = Visibility.Collapsed;
                SourcePopoverGlass.SuspendBackdropSync = false;
            }
        };
        SourcePopoverCard.BeginAnimation(OpacityProperty, fadeOut);
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.94, TimeSpan.FromMilliseconds(150)) { EasingFunction = ease });
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.94, TimeSpan.FromMilliseconds(150)) { EasingFunction = ease });
        SourcePopoverTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-6.0, TimeSpan.FromMilliseconds(150)) { EasingFunction = ease });
    }

    private void OnToggleSourcePopoverClick(object sender, RoutedEventArgs e)
    {
        if (IsSourcePopoverOpen)
        {
            CloseSourcePopover();
            return;
        }
        OpenSourcePopover();
    }

    private void OpenSourcePopover()
    {
        IsSourcePopoverOpen = true;
        var gen = ++_popoverAnimGen;
        if (BtnSourcePicker.IsLoaded && SidebarRootGrid.IsLoaded)
        {
            var bottomLeft = BtnSourcePicker.TranslatePoint(new Point(0, BtnSourcePicker.ActualHeight + 6), SidebarRootGrid);
            SourcePopoverCard.Margin = new Thickness(12, Math.Max(90, bottomLeft.Y), 12, 0);
        }
        // 在无缩放静息坐标下先完成静态布局测量并锁定实景折射取景框，再于整段 220ms 弹性展开期间冻结 Viewbox，
        // 彻底杜绝 IsVisibleChanged(Loaded) 与 150ms fadeIn 回调在 BackEase 过冲瞬间重算取景框引发的背景闪烁。
        SourcePopoverGlass.SuspendBackdropSync = false;
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        SourcePopoverTranslate.BeginAnimation(TranslateTransform.YProperty, null);
        SourcePopoverCard.BeginAnimation(OpacityProperty, null);
        SourcePopoverScale.ScaleX = 1.0;
        SourcePopoverScale.ScaleY = 1.0;
        SourcePopoverTranslate.Y = 0.0;
        SourcePopoverCard.Opacity = 0.0;

        SourcePopoverOverlay.Visibility = Visibility.Visible;
        SourcePopoverOverlay.UpdateLayout();
        if (Vm is not null) UpdateSourceSelectorVisuals(Vm.SelectedPlatformId, Vm.IsLightTheme);
        SyncLiquidGlassBackdrops();
        SourcePopoverGlass.SuspendBackdropSync = true;

        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.24 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(220);
        var scaleYAnim = new DoubleAnimation(0.94, 1.0, dur) { EasingFunction = spring };
        scaleYAnim.Completed += (_, _) =>
        {
            if (_popoverAnimGen == gen && IsSourcePopoverOpen)
            {
                SourcePopoverGlass.SuspendBackdropSync = false;
                SyncLiquidGlassBackdrops();
            }
        };
        SourcePopoverCard.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(150)) { EasingFunction = fade });
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.94, 1.0, dur) { EasingFunction = spring });
        SourcePopoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, scaleYAnim);
        SourcePopoverTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-6.0, 0.0, dur) { EasingFunction = spring });
    }

    private void OnSourceOverlayBackdropMouseDown(object sender, MouseButtonEventArgs e)
    {
        CloseSourcePopover();
        e.Handled = true;
    }

    private void OnSidebarNavScrollChanged(object sender, ScrollChangedEventArgs e)
    {
        if (IsSourcePopoverOpen) SyncLiquidGlassBackdrops();
    }

    private void OnSourcePopoverManageClick(object sender, RoutedEventArgs e)
    {
        CloseSourcePopover();
        if (Vm is not null) Vm.ActivePage = "plugins";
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
            Vm.OpenSearchHubView();
            UpdateActiveHighlight(Vm.ActivePage, Vm.SelectedPlatformId, Vm.IsLightTheme);
            return;
        }
        if (page == "discover")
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

    private async void OnSelectPlatformClick(object sender, RoutedEventArgs e)
    {
        CloseSourcePopover();
        if (Vm is not null && sender is Button { Tag: string sourceId })
        {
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

    private CodaOmni.Windows.Services.PlaylistCoverImage? _draftNewPlaylistCover;

    private void UpdateDraftNewPlaylistCoverPreview()
    {
        if (_draftNewPlaylistCover is null)
        {
            NewPlaylistCoverPreview.Visibility = Visibility.Collapsed;
            NewPlaylistCoverFallback.Visibility = Visibility.Visible;
            CodaOmni.Windows.Services.ArtworkImageHelper.SetCoverUrl(NewPlaylistCoverPreview, null);
            PickNewPlaylistCoverBtn.Content = "自选封面";
            ClearNewPlaylistCoverBtn.Visibility = Visibility.Collapsed;
        }
        else
        {
            CodaOmni.Windows.Services.ArtworkImageHelper.SetCoverUrl(NewPlaylistCoverPreview, _draftNewPlaylistCover.ToDataUri());
            NewPlaylistCoverPreview.Visibility = Visibility.Visible;
            NewPlaylistCoverFallback.Visibility = Visibility.Collapsed;
            PickNewPlaylistCoverBtn.Content = "更换封面";
            ClearNewPlaylistCoverBtn.Visibility = Visibility.Visible;
        }
    }

    private void OnPickNewPlaylistCoverClick(object sender, RoutedEventArgs e)
    {
        var dlg = new Microsoft.Win32.OpenFileDialog
        {
            Filter = "图片文件 (*.jpg;*.jpeg;*.png;*.webp;*.bmp)|*.jpg;*.jpeg;*.png;*.webp;*.bmp",
        };
        if (dlg.ShowDialog() != true) return;
        try
        {
            _draftNewPlaylistCover = CodaOmni.Windows.Services.PlaylistCoverService.ProcessLocalCoverFile(dlg.FileName);
            UpdateDraftNewPlaylistCoverPreview();
            Vm?.ShowToast("已选定新建歌单封面预览");
        }
        catch (Exception ex)
        {
            Vm?.ShowToast($"封面处理失败，已保留原封面：{ex.Message}");
        }
    }

    private void OnClearNewPlaylistCoverClick(object sender, RoutedEventArgs e)
    {
        _draftNewPlaylistCover = null;
        UpdateDraftNewPlaylistCoverPreview();
    }

    private void OnToggleNewPlaylistClick(object sender, RoutedEventArgs e)
    {
        var open = NewPlaylistBar.Visibility != Visibility.Visible;
        NewPlaylistBar.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
        if (open)
        {
            NewPlaylistNameBox.Text = string.Empty;
            _draftNewPlaylistCover = null;
            UpdateDraftNewPlaylistCoverPreview();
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
            _draftNewPlaylistCover = null;
            UpdateDraftNewPlaylistCoverPreview();
            NewPlaylistBar.Visibility = Visibility.Collapsed;
        }
    }

    private async Task CreatePlaylistFromBoxAsync()
    {
        if (Vm is null) return;
        var created = Vm.CreateLocalPlaylist(NewPlaylistNameBox.Text, _draftNewPlaylistCover);
        if (created is not null)
        {
            NewPlaylistNameBox.Text = string.Empty;
            _draftNewPlaylistCover = null;
            UpdateDraftNewPlaylistCoverPreview();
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
