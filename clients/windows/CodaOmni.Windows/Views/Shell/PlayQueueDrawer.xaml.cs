// 全局右侧悬浮液态玻璃播放列表抽屉后台逻辑：iOS 弹簧滑入/收起、深浅主题零黑边材质、单首切歌与删除队列。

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
    public bool IsOpen { get; private set; }

    private MainViewModel? Vm => DataContext as MainViewModel;

    public PlayQueueDrawer()
    {
        InitializeComponent();
        ApplyTheme(false);
    }

    public void ApplyTheme(bool isLight) => DrawerGlass.IsLightTheme = isLight;

    public void SyncBackdrop(FrameworkElement backdropSource)
    {
        if (Visibility == Visibility.Visible)
        {
            DrawerGlass.SyncBackdrop(backdropSource);
        }
    }

    public void Toggle(bool isLight)
    {
        if (IsOpen) Close(instant: false);
        else Open(isLight, instant: false);
    }

    public void Open(bool isLight, bool instant = false)
    {
        ApplyTheme(isLight);
        IsOpen = true;
        Visibility = Visibility.Visible;

        if (instant)
        {
            DrawerPanel.BeginAnimation(OpacityProperty, null);
            DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, null);
            DrawerPanel.Opacity = 1.0;
            DrawerTranslate.X = 0.0;
            InvalidateMeasure();
            UpdateLayout();
            return;
        }

        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.18 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        DrawerPanel.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(200)) { EasingFunction = fade });
        DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(32.0, 0.0, TimeSpan.FromMilliseconds(320)) { EasingFunction = spring });
    }

    public void Close(bool instant = false)
    {
        if (!IsOpen && Visibility != Visibility.Visible) return;
        IsOpen = false;
        if (instant)
        {
            DrawerPanel.BeginAnimation(OpacityProperty, null);
            DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, null);
            DrawerPanel.Opacity = 0.0;
            DrawerTranslate.X = 34.0;
            Visibility = Visibility.Collapsed;
            return;
        }

        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var fadeOut = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(180)) { EasingFunction = ease };
        fadeOut.Completed += (_, _) =>
        {
            if (!IsOpen) Visibility = Visibility.Collapsed;
        };
        DrawerPanel.BeginAnimation(OpacityProperty, fadeOut);
        DrawerTranslate.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(28.0, TimeSpan.FromMilliseconds(210)) { EasingFunction = ease });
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
}
