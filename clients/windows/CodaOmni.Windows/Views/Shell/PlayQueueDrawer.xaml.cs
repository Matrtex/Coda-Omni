// 全局右侧悬浮真磨砂播放列表抽屉后台逻辑：世界坐标锁死实时磨砂、120fps 离屏合成展开/收起、UI 虚拟化百首零卡顿。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class PlayQueueDrawer : UserControl
{
    private static readonly SolidColorBrush DarkFrostedVeil = CreateFrozenBrush(0x74, 0x0E, 0x0F, 0x14);
    private static readonly SolidColorBrush LightFrostedVeil = CreateFrozenBrush(0x88, 0xFA, 0xFA, 0xFC);

    private static readonly BitmapCache DrawerSlideCache = new()
    {
        EnableClearType = false,
        RenderAtScale = 1.0,
        SnapsToDevicePixels = false
    };

    private int _animGen;
    private FrameworkElement? _lastBackdropSource;

    public bool IsOpen { get; private set; }

    private MainViewModel? Vm => DataContext as MainViewModel;

    public PlayQueueDrawer()
    {
        InitializeComponent();
        ApplyTheme(false);
    }

    public void ApplyTheme(bool isLight)
    {
        DrawerGlass.IsLightTheme = isLight;
        DrawerSurfaceShell.Background = isLight ? LightFrostedVeil : DarkFrostedVeil;
    }

    public void SyncBackdrop(FrameworkElement backdropSource)
    {
        _lastBackdropSource = backdropSource;
        if (Visibility == Visibility.Visible)
        {
            DrawerGlass.SyncBackdrop(backdropSource);
        }
    }

    public void Toggle(bool isLight, FrameworkElement? backdropSource = null)
    {
        if (IsOpen) Close(instant: false);
        else Open(isLight, instant: false, backdropSource: backdropSource);
    }

    public void Open(bool isLight, bool instant = false, FrameworkElement? backdropSource = null)
    {
        if (backdropSource is not null) _lastBackdropSource = backdropSource;
        ApplyTheme(isLight);
        IsOpen = true;
        var gen = ++_animGen;

        // 先在世界坐标静止位（DrawerPanel X=0）完成布局与 26px 真磨砂取景对齐，杜绝首帧透明与背景图随抽屉侧滑的假磨砂感
        DrawerGlass.CacheMode = null;
        DrawerGlass.SuspendBackdropSync = false;
        DrawerPanel.BeginAnimation(OpacityProperty, null);
        DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, null);
        DrawerTranslate.X = 0.0;
        DrawerPanel.Opacity = instant ? 1.0 : 0.0;
        Visibility = Visibility.Visible;
        UpdateLayout();
        if (_lastBackdropSource is { } src)
        {
            DrawerGlass.SyncBackdrop(src);
        }

        if (instant)
        {
            return;
        }

        // 动效期间仅缓存静止的真磨砂玻璃底面，内层列表独立滑入不触发底层模糊重绘，100+ 曲目下稳锁 120fps
        DrawerGlass.SuspendBackdropSync = true;
        DrawerGlass.CacheMode = DrawerSlideCache;
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var fadeIn = new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(190)) { EasingFunction = ease };
        var contentSlide = new DoubleAnimation(18.0, 0.0, TimeSpan.FromMilliseconds(230)) { EasingFunction = ease };
        contentSlide.Completed += (_, _) =>
        {
            if (_animGen == gen && IsOpen)
            {
                DrawerGlass.CacheMode = null;
                DrawerGlass.SuspendBackdropSync = false;
                if (_lastBackdropSource is { } liveSrc) DrawerGlass.SyncBackdrop(liveSrc);
            }
        };
        DrawerPanel.BeginAnimation(OpacityProperty, fadeIn);
        DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, contentSlide);
    }

    public void Close(bool instant = false)
    {
        if (!IsOpen && Visibility != Visibility.Visible) return;
        IsOpen = false;
        var gen = ++_animGen;
        if (instant)
        {
            DrawerGlass.CacheMode = null;
            DrawerGlass.SuspendBackdropSync = false;
            DrawerPanel.BeginAnimation(OpacityProperty, null);
            DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, null);
            DrawerPanel.Opacity = 0.0;
            DrawerTranslate.X = 18.0;
            Visibility = Visibility.Collapsed;
            return;
        }

        DrawerGlass.SuspendBackdropSync = true;
        DrawerGlass.CacheMode = DrawerSlideCache;
        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var fadeOut = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(155)) { EasingFunction = ease };
        fadeOut.Completed += (_, _) =>
        {
            if (_animGen == gen && !IsOpen)
            {
                DrawerGlass.CacheMode = null;
                DrawerGlass.SuspendBackdropSync = false;
                Visibility = Visibility.Collapsed;
            }
        };
        DrawerPanel.BeginAnimation(OpacityProperty, fadeOut);
        DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(14.0, TimeSpan.FromMilliseconds(155)) { EasingFunction = ease });
    }

    private void OnScrimMouseDown(object sender, MouseButtonEventArgs e) => Close();
    private void OnCloseClick(object sender, RoutedEventArgs e) => Close();
    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => Vm?.CycleLoopMode();
    private void OnClearQueueClick(object sender, RoutedEventArgs e) => Vm?.ClearPlayQueue();

    private void OnGoHomeClick(object sender, RoutedEventArgs e)
    {
        Close();
        if (Vm is not null) Vm.ActivePage = "home";
    }

    private async void OnQueueRowClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: SongItem song })
        {
            await Vm.JumpToQueueSongAsync(song);
        }
    }

    private async void OnRemoveQueueItemClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (Vm is not null && sender is FrameworkElement { DataContext: SongItem song })
        {
            await Vm.RemoveFromPlayQueueAsync(song);
        }
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
