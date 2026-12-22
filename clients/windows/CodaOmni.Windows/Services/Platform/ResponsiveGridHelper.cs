// Windows 宽屏自适应网格辅助器：根据当前工作区真实宽度实时计算 UniformGrid 列数，最大化/拉宽窗口时内容自然展开铺满。

using System.Windows;
using System.Windows.Controls.Primitives;

namespace CodaOmni.Windows.Services;

public static class ResponsiveGridHelper
{
    public static readonly DependencyProperty TargetItemWidthProperty =
        DependencyProperty.RegisterAttached(
            "TargetItemWidth",
            typeof(double),
            typeof(ResponsiveGridHelper),
            new PropertyMetadata(0.0, OnResponsiveConfigChanged));

    public static readonly DependencyProperty MinColumnsProperty =
        DependencyProperty.RegisterAttached(
            "MinColumns",
            typeof(int),
            typeof(ResponsiveGridHelper),
            new PropertyMetadata(1, OnResponsiveConfigChanged));

    public static readonly DependencyProperty MaxColumnsProperty =
        DependencyProperty.RegisterAttached(
            "MaxColumns",
            typeof(int),
            typeof(ResponsiveGridHelper),
            new PropertyMetadata(12, OnResponsiveConfigChanged));

    public static double GetTargetItemWidth(DependencyObject obj) => (double)obj.GetValue(TargetItemWidthProperty);
    public static void SetTargetItemWidth(DependencyObject obj, double value) => obj.SetValue(TargetItemWidthProperty, value);

    public static int GetMinColumns(DependencyObject obj) => (int)obj.GetValue(MinColumnsProperty);
    public static void SetMinColumns(DependencyObject obj, int value) => obj.SetValue(MinColumnsProperty, value);

    public static int GetMaxColumns(DependencyObject obj) => (int)obj.GetValue(MaxColumnsProperty);
    public static void SetMaxColumns(DependencyObject obj, int value) => obj.SetValue(MaxColumnsProperty, value);

    /// 计算给定可用宽度与目标单卡宽度下的自适应列数（纯函数，便于单元测试校验）。
    public static int ComputeColumns(double availableWidth, double targetItemWidth, int minColumns, int maxColumns)
    {
        var lo = Math.Max(1, minColumns);
        var hi = Math.Max(lo, maxColumns);
        if (availableWidth <= 1.0 || targetItemWidth <= 1.0) return lo;
        var cols = (int)Math.Floor((availableWidth + 14.0) / targetItemWidth);
        return Math.Clamp(cols, lo, hi);
    }

    private static void OnResponsiveConfigChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not UniformGrid grid) return;
        grid.SizeChanged -= OnGridSizeChanged;
        grid.Loaded -= OnGridLoaded;
        if (GetTargetItemWidth(grid) > 1.0)
        {
            grid.SizeChanged += OnGridSizeChanged;
            grid.Loaded += OnGridLoaded;
            ApplyColumns(grid, grid.ActualWidth);
        }
    }

    private static void OnGridLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is UniformGrid grid) ApplyColumns(grid, grid.ActualWidth);
    }

    private static void OnGridSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (sender is UniformGrid grid) ApplyColumns(grid, e.NewSize.Width);
    }

    private static void ApplyColumns(UniformGrid grid, double width)
    {
        if (width <= 1.0) return;
        var cols = ComputeColumns(width, GetTargetItemWidth(grid), GetMinColumns(grid), GetMaxColumns(grid));
        if (grid.Columns != cols)
        {
            grid.Columns = cols;
        }
    }
}
