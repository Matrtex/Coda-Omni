// Windows 悬浮液态玻璃迷你播放条控件后台逻辑：负责实时折射取景同步、鼠标径向聚光灯与播控事件。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class FloatingPlayerBarView : UserControl
{
    public event EventHandler? VisualLayoutChanged;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public FloatingPlayerBarView()
    {
        InitializeComponent();
    }

    public void SyncBackdrop(FrameworkElement scrollSource)
    {
        if (FloatingGlassPill.ActualWidth <= 1 || FloatingGlassPill.ActualHeight <= 1) return;
        if (scrollSource.ActualWidth <= 1 || scrollSource.ActualHeight <= 1) return;
        if (PresentationSource.FromVisual(FloatingGlassPill) is null || PresentationSource.FromVisual(scrollSource) is null) return;
        LiquidBackdropBrush.Visual = scrollSource;
        var w = FloatingGlassPill.ActualWidth;
        var h = FloatingGlassPill.ActualHeight;
        var radius = h / 2.0;
        FloatingGlassClipLayer.Clip = new RectangleGeometry(new Rect(0, 0, w, h), radius, radius);
        var origin = FloatingGlassPill.TranslatePoint(new Point(0, 0), scrollSource);
        var insetX = w * 0.04;
        var insetY = h * 0.18;
        LiquidBackdropBrush.Viewbox = new Rect(
            origin.X + insetX,
            origin.Y + insetY,
            Math.Max(1, w - insetX * 2),
            Math.Max(1, h - insetY * 2));
    }

    private void OnPillSizeChanged(object sender, SizeChangedEventArgs e) =>
        VisualLayoutChanged?.Invoke(this, EventArgs.Empty);

    private void OnGlassPillMouseMove(object sender, MouseEventArgs e)
    {
        if (FloatingGlassPill.ActualWidth <= 1 || FloatingGlassPill.ActualHeight <= 1) return;
        var pos = e.GetPosition(FloatingGlassPill);
        var rel = new Point(pos.X / FloatingGlassPill.ActualWidth, pos.Y / FloatingGlassPill.ActualHeight);
        GlassSpotlightBrush.Center = rel;
        GlassSpotlightBrush.GradientOrigin = rel;
        GlassSpotlightOverlay.Opacity = 1.0;
    }

    private void OnGlassPillMouseLeave(object sender, MouseEventArgs e) =>
        GlassSpotlightOverlay.Opacity = 0.0;

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => Vm?.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayPreviousAsync(); }
    private async void OnNextClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayNextAsync(true); }
    private void OnLikeClick(object sender, RoutedEventArgs e) => Vm?.ToggleLikeCurrent();
    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => Vm?.CycleLoopMode();
    private void OnOpenLyricsStage(object sender, RoutedEventArgs e) { if (Vm is not null) Vm.ActivePage = "lyrics"; }

    private void OnProgressSeekCompleted(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is Slider slider)
        {
            Vm.SeekToMs((long)(slider.Value * 1000.0));
        }
    }
}
