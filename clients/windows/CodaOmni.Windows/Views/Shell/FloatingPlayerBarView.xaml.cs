// Windows 悬浮播放胶囊后台逻辑：按工作区黄金比例 φ⁻¹(0.618) 动态约束胶囊宽幅，并委托唯一 LiquidGlassSurface 渲染深浅液态玻璃。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class FloatingPlayerBarView : UserControl
{
    public const double GoldenWidthRatio = 0.618;
    public const double MinPillWidth = 540.0;
    public const double MaxPillWidth = 720.0;

    public event EventHandler? VisualLayoutChanged;
    public event EventHandler? QueueDrawerToggleRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public FloatingPlayerBarView()
    {
        InitializeComponent();
        Loaded += (_, _) =>
        {
            ApplyGoldenProportion(ActualWidth);
            ApplyThemeGlassTuning(Vm?.IsLightTheme ?? false);
        };
    }

    /// 根据当前右侧工作区宽度计算 Apple Music 风格黄金比例（0.618）胶囊宽度，兼顾小窗留白与大屏优雅悬浮感。
    public static double ComputeGoldenPillWidth(double workspaceWidth)
    {
        if (workspaceWidth <= 1.0) return 644.0;
        var maxFit = Math.Max(420.0, workspaceWidth - 48.0);
        var golden = Math.Round(workspaceWidth * GoldenWidthRatio);
        return Math.Min(maxFit, Math.Clamp(golden, MinPillWidth, MaxPillWidth));
    }

    private void ApplyGoldenProportion(double workspaceWidth)
    {
        if (workspaceWidth <= 1.0) return;
        var target = ComputeGoldenPillWidth(workspaceWidth);
        if (Math.Abs(FloatingGlassPill.Width - target) > 0.5)
        {
            FloatingGlassPill.Width = target;
        }
    }

    /// 统一切换唯一液态玻璃组件的深浅光学参数（零独立着色器或阴影定义）。
    public void ApplyThemeGlassTuning(bool isLight) => BarGlass.IsLightTheme = isLight;

    public void SyncBackdrop(FrameworkElement backdropSource) => BarGlass.SyncBackdrop(backdropSource);

    public void SetPreviewScrubVisual(bool active, double previewRatio = 0.38) =>
        FloatingProgressBar.SetPreviewScrubVisual(active, previewRatio);

    private void OnHostSizeChanged(object sender, SizeChangedEventArgs e) =>
        ApplyGoldenProportion(e.NewSize.Width);

    private void OnPillSizeChanged(object sender, SizeChangedEventArgs e) =>
        VisualLayoutChanged?.Invoke(this, EventArgs.Empty);

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => Vm?.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayPreviousAsync(); }
    private async void OnNextClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayNextAsync(true); }
    private void OnLikeClick(object sender, RoutedEventArgs e) => Vm?.ToggleLikeCurrent();
    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => Vm?.CycleLoopMode();
    private void OnToggleQueueClick(object sender, RoutedEventArgs e) => QueueDrawerToggleRequested?.Invoke(this, EventArgs.Empty);
    private void OnOpenLyricsStage(object sender, RoutedEventArgs e) { if (Vm is not null) Vm.ActivePage = "lyrics"; }

    private void OnFloatingScrubStarted() => Vm?.BeginScrub();
    private void OnFloatingScrubPreview(double seconds) => Vm?.PreviewScrubMs((long)(seconds * 1000.0));
    private void OnFloatingScrubCommitted(double seconds) => Vm?.EndScrubMs((long)(seconds * 1000.0));
    private void OnFloatingEmptyTrackClicked() => Vm?.NotifyEmptyTrackInteraction();

    private void OnVolumeMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (Vm is null || e.Delta == 0) return;
        Vm.AdjustVolumeByDelta(e.Delta > 0 ? 0.05 : -0.05);
        e.Handled = true;
    }
}
