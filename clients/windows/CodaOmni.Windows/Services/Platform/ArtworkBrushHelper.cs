// Windows 端低饱和北欧杂志风专辑封面画刷转换器：与 Web 端统一克制质感，杜绝刺眼高饱和色块。

using System.Globalization;
using System.Windows;
using System.Windows.Data;
using System.Windows.Media;

namespace CodaOmni.Windows.Services;

public sealed class SongCoverBrushConverter : IValueConverter
{
    private static readonly LinearGradientBrush[] EditorialSleeves =
    {
        MakeSleeve(0x1E, 0x2B, 0x44, 0x2F, 0x45, 0x66, 0x13, 0x19, 0x27), // Nocturne Indigo
        MakeSleeve(0x21, 0x2E, 0x35, 0x36, 0x4E, 0x58, 0x16, 0x1D, 0x22), // Glass Slate
        MakeSleeve(0x32, 0x22, 0x2D, 0x52, 0x34, 0x41, 0x1B, 0x14, 0x19), // Velvet Dusk
        MakeSleeve(0x1D, 0x2B, 0x25, 0x2E, 0x46, 0x3C, 0x12, 0x1A, 0x16), // Still Pine
        MakeSleeve(0x27, 0x25, 0x38, 0x41, 0x3E, 0x5C, 0x16, 0x16, 0x21), // Clear Violet
        MakeSleeve(0x30, 0x2D, 0x29, 0x52, 0x4A, 0x41, 0x1D, 0x1B, 0x19)  // Open Sand
    };

    private static LinearGradientBrush MakeSleeve(
        byte r0, byte g0, byte b0,
        byte r1, byte g1, byte b1,
        byte r2, byte g2, byte b2)
    {
        var brush = new LinearGradientBrush
        {
            StartPoint = new Point(0, 0),
            EndPoint = new Point(1, 1)
        };
        brush.GradientStops.Add(new GradientStop(Color.FromRgb(r0, g0, b0), 0.0));
        brush.GradientStops.Add(new GradientStop(Color.FromRgb(r1, g1, b1), 0.48));
        brush.GradientStops.Add(new GradientStop(Color.FromRgb(r2, g2, b2), 1.0));
        brush.Freeze();
        return brush;
    }

    public static LinearGradientBrush CreateGradientForSeed(string? seed)
    {
        if (string.IsNullOrEmpty(seed)) return EditorialSleeves[0];
        var hash = 17;
        foreach (var ch in seed) hash = unchecked(hash * 31 + ch);
        var idx = Math.Abs(hash) % EditorialSleeves.Length;
        return EditorialSleeves[idx];
    }

    public object Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        return CreateGradientForSeed(value?.ToString());
    }

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        throw new NotSupportedException();
    }
}
