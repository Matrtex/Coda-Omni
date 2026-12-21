// Windows 原生极简几何矢量图标工厂：与 core/src/design/icons.ts 全端 1:1 对齐，纯净实心剪影与利落线条，零冗余装饰。

using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Services;

public enum CodaIconTone
{
    InactiveDark,
    InactiveLight,
    Active,
    ActiveLight,
    WhiteMuted
}

public static class CodaIconFactory
{
    private sealed record IconSpec(string[] FilledPaths, string[] StrokePaths);

    private static readonly Dictionary<string, IconSpec> Specs = new(StringComparer.Ordinal)
    {
        ["home"] = new(
            ["M 12,3.6 L 3.8,10.6 C 3.3,11.0 3.6,11.8 4.3,11.8 H 5.6 V 18.8 C 5.6,19.7 6.3,20.4 7.2,20.4 H 10.0 V 15.2 C 10.0,14.5 10.6,14.0 11.3,14.0 H 12.7 C 13.4,14.0 14.0,14.5 14.0,15.2 V 20.4 H 16.8 C 17.7,20.4 18.4,19.7 18.4,18.8 V 11.8 H 19.7 C 20.4,11.8 20.7,11.0 20.2,10.6 Z"],
            []
        ),
        ["search"] = new(
            [],
            [
                "M 10.8,4.5 A 6.3,6.3 0 1 0 10.8,17.1 A 6.3,6.3 0 1 0 10.8,4.5 Z",
                "M 15.5,15.5 L 19.8,19.8"
            ]
        ),
        ["coverFlow"] = new(
            [
                "M 8.2,5.6 H 15.8 A 1.8,1.8 0 0 1 17.6,7.4 V 16.6 A 1.8,1.8 0 0 1 15.8,18.4 H 8.2 A 1.8,1.8 0 0 1 6.4,16.6 V 7.4 A 1.8,1.8 0 0 1 8.2,5.6 Z"
            ],
            [
                "M 3.6,7.8 V 16.2",
                "M 20.4,7.8 V 16.2"
            ]
        ),
        ["nowPlaying"] = new(
            [
                "M 5.4,10.0 A 1.4,1.4 0 0 1 8.2,10.0 V 18.0 A 1.4,1.4 0 0 1 5.4,18.0 Z",
                "M 10.6,5.6 A 1.4,1.4 0 0 1 13.4,5.6 V 18.0 A 1.4,1.4 0 0 1 10.6,18.0 Z",
                "M 15.8,8.4 A 1.4,1.4 0 0 1 18.6,8.4 V 18.0 A 1.4,1.4 0 0 1 15.8,18.0 Z"
            ],
            []
        ),
        ["liked"] = new(
            ["M 12,20.2 C 12,20.2 4.0,15.1 4.0,9.4 C 4.0,6.4 6.3,4.2 9.1,4.2 C 10.7,4.2 12,5.3 12,5.3 C 12,5.3 13.3,4.2 14.9,4.2 C 17.7,4.2 20.0,6.4 20.0,9.4 C 20.0,15.1 12,20.2 12,20.2 Z"],
            []
        ),
        ["report"] = new(
            ["M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.5 C 11.1,7.0 11.5,6.6 12.0,6.6 C 12.5,6.6 12.9,7.0 12.9,7.5 V 11.6 L 15.6,13.2 C 16.0,13.5 16.2,14.0 15.9,14.5 C 15.6,14.9 15.1,15.0 14.6,14.7 L 11.5,12.8 C 11.3,12.6 11.1,12.3 11.1,12.0 Z"],
            []
        ),
        ["allPlatforms"] = new(
            [
                "M 5.6,4.2 H 9.0 A 1.6,1.6 0 0 1 10.6,5.8 V 9.2 A 1.6,1.6 0 0 1 9.0,10.8 H 5.6 A 1.6,1.6 0 0 1 4.0,9.2 V 5.8 A 1.6,1.6 0 0 1 5.6,4.2 Z",
                "M 15.0,4.2 H 18.4 A 1.6,1.6 0 0 1 20.0,5.8 V 9.2 A 1.6,1.6 0 0 1 18.4,10.8 H 15.0 A 1.6,1.6 0 0 1 13.4,9.2 V 5.8 A 1.6,1.6 0 0 1 15.0,4.2 Z",
                "M 5.6,13.4 H 9.0 A 1.6,1.6 0 0 1 10.6,15.0 V 18.4 A 1.6,1.6 0 0 1 9.0,20.0 H 5.6 A 1.6,1.6 0 0 1 4.0,18.4 V 15.0 A 1.6,1.6 0 0 1 5.6,13.4 Z",
                "M 15.0,13.4 H 18.4 A 1.6,1.6 0 0 1 20.0,15.0 V 18.4 A 1.6,1.6 0 0 1 18.4,20.0 H 15.0 A 1.6,1.6 0 0 1 13.4,18.4 V 15.0 A 1.6,1.6 0 0 1 15.0,13.4 Z"
            ],
            []
        ),
        ["platforms"] = new(
            [
                "M 12,4.2 A 3.7,3.7 0 1 0 12,11.6 A 3.7,3.7 0 1 0 12,4.2 Z",
                "M 5.0,19.4 C 5.5,15.6 8.4,13.6 12,13.6 C 15.6,13.6 18.5,15.6 19.0,19.4 C 19.1,19.9 18.7,20.3 18.1,20.3 H 5.9 C 5.3,20.3 4.9,19.9 5.0,19.4 Z"
            ],
            []
        ),
        ["localMusic"] = new(
            ["M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.6 C 11.1,7.1 11.5,6.7 12,6.7 C 12.5,6.7 12.9,7.1 12.9,7.6 V 13.0 L 14.8,11.1 C 15.1,10.8 15.7,10.8 16.0,11.1 C 16.3,11.4 16.3,12.0 16.0,12.3 L 12.6,15.7 C 12.3,16.0 11.7,16.0 11.4,15.7 L 8.0,12.3 C 7.7,12.0 7.7,11.4 8.0,11.1 C 8.3,10.8 8.9,10.8 9.2,11.1 L 11.1,13.0 Z"],
            []
        ),
        ["desktopLyrics"] = new(
            [],
            [
                "M 6.0,5.2 H 18.0 A 2.4,2.4 0 0 1 20.4,7.6 V 15.0 A 2.4,2.4 0 0 1 18.0,17.4 H 10.6 L 6.4,20.4 V 17.4 H 6.0 A 2.4,2.4 0 0 1 3.6,15.0 V 7.6 A 2.4,2.4 0 0 1 6.0,5.2 Z",
                "M 8.0,10.0 H 16.0",
                "M 8.0,13.2 H 13.2"
            ]
        ),
        ["settings"] = new(
            [],
            [
                "M 12,8.8 A 3.2,3.2 0 1 0 12,15.2 A 3.2,3.2 0 1 0 12,8.8 Z",
                "M 19.4,15.0 A 1.65,1.65 0 0 0 19.7,16.8 L 19.8,16.9 A 2.0,2.0 0 0 1 16.9,19.8 L 16.8,19.7 A 1.65,1.65 0 0 0 15.0,19.4 A 1.65,1.65 0 0 0 14.0,20.9 V 21.1 A 2.0,2.0 0 0 1 10.0,21.1 V 21.0 A 1.65,1.65 0 0 0 8.9,19.5 A 1.65,1.65 0 0 0 7.1,19.8 L 7.0,19.9 A 2.0,2.0 0 0 1 4.1,17.0 L 4.2,16.9 A 1.65,1.65 0 0 0 4.5,15.1 A 1.65,1.65 0 0 0 3.0,14.1 H 2.9 A 2.0,2.0 0 0 1 2.9,10.1 H 3.0 A 1.65,1.65 0 0 0 4.5,9.0 A 1.65,1.65 0 0 0 4.2,7.2 L 4.1,7.1 A 2.0,2.0 0 0 1 7.0,4.2 L 7.1,4.3 A 1.65,1.65 0 0 0 8.9,4.6 H 9.0 A 1.65,1.65 0 0 0 10.0,3.1 V 2.9 A 2.0,2.0 0 0 1 14.0,2.9 V 3.0 A 1.65,1.65 0 0 0 15.0,4.5 A 1.65,1.65 0 0 0 16.8,4.2 L 16.9,4.1 A 2.0,2.0 0 0 1 19.8,7.0 L 19.7,7.1 A 1.65,1.65 0 0 0 19.4,8.9 V 9.0 A 1.65,1.65 0 0 0 20.9,10.0 H 21.1 A 2.0,2.0 0 0 1 21.1,14.0 H 21.0 A 1.65,1.65 0 0 0 19.4,15.0 Z"
            ]
        ),
        ["themeLight"] = new(
            ["M 12,8.0 A 4.0,4.0 0 1 0 12,16.0 A 4.0,4.0 0 1 0 12,8.0 Z"],
            [
                "M 12,3.4 V 5.2",
                "M 12,18.8 V 20.6",
                "M 3.4,12 H 5.2",
                "M 18.8,12 H 20.6",
                "M 5.9,5.9 L 7.2,7.2",
                "M 16.8,16.8 L 18.1,18.1",
                "M 18.1,5.9 L 16.8,7.2",
                "M 7.2,16.8 L 5.9,18.1"
            ]
        ),
        ["themeDark"] = new(
            ["M 19.2,14.6 A 7.4,7.4 0 1 1 9.4,4.8 A 6.0,6.0 0 0 0 19.2,14.6 Z"],
            []
        ),
    };

    private static readonly Dictionary<(string Key, CodaIconTone Tone), DrawingImage> Cache = new();

    public static DrawingImage Get(string key, CodaIconTone tone)
    {
        var cacheKey = (key, tone);
        if (Cache.TryGetValue(cacheKey, out var cached)) return cached;
        if (!Specs.TryGetValue(key, out var spec)) spec = Specs["home"];

        var color = tone switch
        {
            CodaIconTone.Active => Color.FromRgb(0xF6, 0xF7, 0xFA),
            CodaIconTone.ActiveLight => Color.FromRgb(0x14, 0x15, 0x18),
            CodaIconTone.InactiveLight => Color.FromRgb(0x4E, 0x52, 0x5C),
            CodaIconTone.WhiteMuted => Color.FromArgb(0xCC, 0xFF, 0xFF, 0xFF),
            _ => Color.FromRgb(0x9A, 0x9E, 0xA8),
        };

        var solidBrush = new SolidColorBrush(color);
        solidBrush.Freeze();
        var pen = new Pen(solidBrush, tone is CodaIconTone.Active or CodaIconTone.ActiveLight ? 2.0 : 1.85)
        {
            StartLineCap = PenLineCap.Round,
            EndLineCap = PenLineCap.Round,
            LineJoin = PenLineJoin.Round
        };
        pen.Freeze();

        var group = new DrawingGroup();
        group.Children.Add(new GeometryDrawing(Brushes.Transparent, null, new RectangleGeometry(new Rect(0, 0, 24, 24))));
        foreach (var d in spec.FilledPaths)
        {
            var g = Geometry.Parse(d);
            g.Freeze();
            group.Children.Add(new GeometryDrawing(solidBrush, null, g));
        }
        foreach (var d in spec.StrokePaths)
        {
            var g = Geometry.Parse(d);
            g.Freeze();
            group.Children.Add(new GeometryDrawing(null, pen, g));
        }
        group.Freeze();

        var img = new DrawingImage(group);
        img.Freeze();
        Cache[cacheKey] = img;
        return img;
    }
}
