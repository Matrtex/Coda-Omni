// 搜索中心「类别浏览」黑胶唱片封套视觉卡模型：哑光黑曜石/瓷白底座、克制微晕配色与专属唱片封套微标。

using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Models;

public sealed class SearchCategoryItem
{
    public string Id { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Subtitle { get; init; } = string.Empty;
    public string Query { get; init; } = string.Empty;
    public string SleeveTag { get; init; } = string.Empty;
    public Brush SleeveGradientBrush { get; init; } = Brushes.DimGray;
    public Brush VinylLabelBrush { get; init; } = Brushes.Gray;
    public Brush SubtleMistBrush { get; init; } = Brushes.Transparent;
    public Brush AccentTextBrush { get; init; } = Brushes.LightGray;
    public Geometry SleeveGlyph { get; init; } = Geometry.Empty;

    public static SearchCategoryItem Create(
        string id,
        string title,
        string subtitle,
        string query,
        string sleeveTag,
        string sleeveTopHex,
        string sleeveBottomHex,
        string accentHex,
        string glyphPath)
    {
        var top = ParseColor(sleeveTopHex, Color.FromRgb(0x34, 0x22, 0x2C));
        var bottom = ParseColor(sleeveBottomHex, Color.FromRgb(0x16, 0x13, 0x1A));
        var accent = ParseColor(accentHex, Color.FromRgb(0xE8, 0x5D, 0x7A));

        var sleeveGrad = new LinearGradientBrush(top, bottom, new Point(0.0, 0.0), new Point(1.0, 1.0));
        sleeveGrad.Freeze();

        var labelBrush = new RadialGradientBrush(
            Color.FromRgb(
                (byte)Math.Min(255, accent.R + 24),
                (byte)Math.Min(255, accent.G + 24),
                (byte)Math.Min(255, accent.B + 24)),
            Color.FromRgb(
                (byte)(accent.R * 0.68),
                (byte)(accent.G * 0.68),
                (byte)(accent.B * 0.68)));
        labelBrush.Freeze();

        var mist = new RadialGradientBrush
        {
            Center = new Point(0.78, 0.50),
            GradientOrigin = new Point(0.78, 0.50),
            RadiusX = 0.68,
            RadiusY = 0.92
        };
        mist.GradientStops.Add(new GradientStop(Color.FromArgb(0x34, accent.R, accent.G, accent.B), 0.0));
        mist.GradientStops.Add(new GradientStop(Color.FromArgb(0x10, accent.R, accent.G, accent.B), 0.55));
        mist.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, accent.R, accent.G, accent.B), 1.0));
        mist.Freeze();

        var accentText = new SolidColorBrush(Color.FromArgb(0xCC, accent.R, accent.G, accent.B));
        accentText.Freeze();

        var geom = Geometry.Parse(glyphPath);
        if (geom.CanFreeze) geom.Freeze();

        return new SearchCategoryItem
        {
            Id = id,
            Title = title,
            Subtitle = subtitle,
            Query = query,
            SleeveTag = sleeveTag,
            SleeveGradientBrush = sleeveGrad,
            VinylLabelBrush = labelBrush,
            SubtleMistBrush = mist,
            AccentTextBrush = accentText,
            SleeveGlyph = geom
        };
    }

    private static Color ParseColor(string hex, Color fallback)
    {
        try
        {
            return ColorConverter.ConvertFromString(hex) is Color c ? c : fallback;
        }
        catch
        {
            return fallback;
        }
    }
}
