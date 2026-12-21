// Windows 悬浮播放胶囊后台逻辑：完全委托给全应用唯一 LiquidGlassSurface 进行实时取景折射与深浅主题切换。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class FloatingPlayerBarView : UserControl
{
    public event EventHandler? VisualLayoutChanged;
    public event EventHandler? QueueDrawerToggleRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public FloatingPlayerBarView()
    {
        InitializeComponent();
        Loaded += (_, _) => ApplyThemeGlassTuning(Vm?.IsLightTheme ?? false);
    }

    /// 统一切换唯一液态玻璃组件的深浅光学参数（零独立着色器或阴影定义）。
    public void ApplyThemeGlassTuning(bool isLight) => BarGlass.IsLightTheme = isLight;

    public void SyncBackdrop(FrameworkElement backdropSource) => BarGlass.SyncBackdrop(backdropSource);

    public void SetPreviewScrubVisual(bool active, double previewRatio = 0.38) =>
        FloatingProgressBar.SetPreviewScrubVisual(active, previewRatio);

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
