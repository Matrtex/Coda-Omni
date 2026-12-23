// 搜索中心「类别浏览」视觉卡片数据模型：双色编辑部渐变、轻盈几何底纹与动态推荐封面联动。

using System.ComponentModel;
using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Models;

public sealed class SearchCategoryItem : INotifyPropertyChanged
{
    private string? _coverUrl;

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Id { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Query { get; init; } = string.Empty;
    public string[] MatchHints { get; init; } = [];
    public Geometry MotifGeometry { get; init; } = Geometry.Empty;
    public Brush CardGradientBrush { get; init; } = Brushes.DimGray;
    public Brush AccentGlowBrush { get; init; } = Brushes.Transparent;

    public string? CoverUrl
    {
        get => _coverUrl;
        set
        {
            if (string.Equals(_coverUrl, value, StringComparison.Ordinal)) return;
            _coverUrl = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CoverUrl)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CoverVisibility)));
        }
    }

    public Visibility CoverVisibility =>
        string.IsNullOrWhiteSpace(_coverUrl) ? Visibility.Collapsed : Visibility.Visible;

    public static SearchCategoryItem Create(
        string id,
        string title,
        string query,
        string startHex,
        string endHex,
        string glowHex,
        string motifPathData,
        params string[] matchHints)
    {
        var start = ParseColor(startHex, Color.FromRgb(0x3B, 0x82, 0xF6));
        var end = ParseColor(endHex, Color.FromRgb(0x1D, 0x4E, 0xD8));
        var glow = ParseColor(glowHex, Color.FromArgb(0x55, 0xFF, 0xFF, 0xFF));

        var grad = new LinearGradientBrush(start, end, new Point(0.0, 0.0), new Point(1.0, 1.0));
        grad.Freeze();

        var radial = new RadialGradientBrush
        {
            Center = new Point(0.82, 0.22),
            GradientOrigin = new Point(0.82, 0.22),
            RadiusX = 0.72,
            RadiusY = 0.85
        };
        radial.GradientStops.Add(new GradientStop(Color.FromArgb(0x58, glow.R, glow.G, glow.B), 0.0));
        radial.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, glow.R, glow.G, glow.B), 1.0));
        radial.Freeze();

        var geom = Geometry.Parse(motifPathData);
        if (geom.CanFreeze) geom.Freeze();

        return new SearchCategoryItem
        {
            Id = id,
            Title = title,
            Query = query,
            MatchHints = matchHints,
            CardGradientBrush = grad,
            AccentGlowBrush = radial,
            MotifGeometry = geom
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
