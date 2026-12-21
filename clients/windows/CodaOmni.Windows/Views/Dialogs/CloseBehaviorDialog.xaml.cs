// Windows 首次关闭行为确认液态玻璃弹窗后台逻辑：支持托盘后台常驻/直接退出单选、不再提醒勾选与键盘快捷键。

using System.IO;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace CodaOmni.Windows.Views;

public partial class CloseBehaviorDialog : Window
{
    public string SelectedAction { get; private set; } = "minimize";
    public bool RememberChoice => ChkRemember.IsChecked == true;

    public CloseBehaviorDialog(string initialAction = "minimize")
    {
        InitializeComponent();
        SelectedAction = string.Equals(initialAction, "exit", StringComparison.OrdinalIgnoreCase)
            ? "exit"
            : "minimize";
        UpdateSelectionVisuals();
        PreviewKeyDown += OnDialogKeyDown;
    }

    private void UpdateSelectionVisuals()
    {
        var isMin = SelectedAction == "minimize";
        ApplyOptionCardStyle(CardMinimizeBg, RadioRingMinimize, RadioDotMinimize, isMin);
        ApplyOptionCardStyle(CardExitBg, RadioRingExit, RadioDotExit, !isMin);
    }

    private static void ApplyOptionCardStyle(
        Shell.IosSquircleBorder cardBg,
        System.Windows.Shapes.Ellipse ring,
        System.Windows.Shapes.Ellipse dot,
        bool selected)
    {
        if (selected)
        {
            cardBg.SetResourceReference(Shell.IosSquircleBorder.BackgroundProperty, "ChipGlassBgBrush");
            cardBg.SetResourceReference(Shell.IosSquircleBorder.BorderBrushProperty, "ChipGlassEdgeBrush");
            var shadow = new DropShadowEffect
            {
                Color = Colors.Black,
                BlurRadius = 16,
                ShadowDepth = 2.8,
                Direction = 270,
                Opacity = 0.055,
                RenderingBias = RenderingBias.Performance
            };
            shadow.Freeze();
            cardBg.Effect = shadow;
            ring.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "AccentBrush");
            dot.SetResourceReference(System.Windows.Shapes.Shape.FillProperty, "AccentBrush");
            dot.Visibility = Visibility.Visible;
        }
        else
        {
            cardBg.SetResourceReference(Shell.IosSquircleBorder.BackgroundProperty, "InputBgBrush");
            cardBg.SetResourceReference(Shell.IosSquircleBorder.BorderBrushProperty, "LiquidGlassEdgeBrush");
            cardBg.Effect = null;
            ring.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "TextTertiaryBrush");
            dot.Visibility = Visibility.Collapsed;
        }
    }

    private void OnHeaderMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left)
        {
            try { DragMove(); } catch { }
        }
    }

    private void OnSelectMinimizeClick(object sender, MouseButtonEventArgs e)
    {
        SelectedAction = "minimize";
        UpdateSelectionVisuals();
    }

    private void OnSelectExitClick(object sender, MouseButtonEventArgs e)
    {
        SelectedAction = "exit";
        UpdateSelectionVisuals();
    }

    private void OnConfirmClick(object sender, RoutedEventArgs e)
    {
        DialogResult = true;
        Close();
    }

    private void OnCancelClick(object sender, RoutedEventArgs e)
    {
        DialogResult = false;
        Close();
    }

    private void OnDialogKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.A && (Keyboard.Modifiers & ModifierKeys.Control) == ModifierKeys.Control)
        {
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Escape)
        {
            DialogResult = false;
            Close();
            e.Handled = true;
        }
        else if (e.Key == Key.Enter)
        {
            DialogResult = true;
            Close();
            e.Handled = true;
        }
    }

    /// 供自动化实机核验输出弹窗高分辨率视觉截图。
    public async Task CapturePreviewAsync(string outPath)
    {
        UpdateSelectionVisuals();
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateLayout();
        await Task.Delay(120);
        var dpi = VisualTreeHelper.GetDpi(CaptureRoot);
        var pxW = Math.Max(1, (int)Math.Round(CaptureRoot.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(CaptureRoot.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(CaptureRoot);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(rtb));
        using var fs = File.Create(outPath);
        encoder.Save(fs);
    }
}
