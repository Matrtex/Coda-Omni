// Windows 原生歌词行数据模型：支持逐字时间戳、稳态排版防回流跳动与连续距离光学景深聚焦。

using System.Collections.Concurrent;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;

namespace CodaOmni.Windows.Models;

public sealed class LyricWordSpan
{
    public string Text { get; set; } = string.Empty;
    public long StartMs { get; set; }
    public long EndMs { get; set; }
}

public sealed class LyricLineItem : INotifyPropertyChanged
{
    private static readonly SolidColorBrush ActiveLightInk = CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush InactiveLightInk = CreateFrozenBrush(0xE8, 0xFF, 0xFF, 0xFF);
    // 浅色背景采用精致 Apple 灰（#3A3A3C / #525257），柔和通透不死黑
    private static readonly SolidColorBrush ActiveDarkInk = CreateFrozenBrush(0xDC, 0x3A, 0x3A, 0x3C);
    private static readonly SolidColorBrush InactiveDarkInk = CreateFrozenBrush(0xB4, 0x52, 0x52, 0x57);

    private static readonly ConcurrentDictionary<int, BlurEffect> SharedBlurPool = new();

    private bool _isActive;
    private double _lineOpacity = 0.36;
    private double _blurRadius = 2.8;
    private Effect? _lineBlurEffect;
    private double _lineScale = 0.96;
    private double _lineFontSize = 26.5;
    private double _lineHeightValue = 37.0;
    private double _translationFontSize = 14.5;
    // 统一锁定 Bold 字重：杜绝焦点进出时 SemiBold/Bold 切换触发 TextFormatter 重排与字符横跳闪烁
    private FontWeight _lineWeight = FontWeights.Bold;
    private Brush _lineForeground = InactiveLightInk;

    public event PropertyChangedEventHandler? PropertyChanged;

    public long StartMs { get; set; }
    public long EndMs { get; set; }
    public string Text { get; set; } = string.Empty;
    public string? Translation { get; set; }
    public string? Romanization { get; set; }
    public bool IsSecondaryAgent { get; set; }
    public List<LyricWordSpan> Words { get; set; } = new();
    public bool HasWordTiming => Words is { Count: > 0 };
    public Visibility TranslationVisibility =>
        string.IsNullOrWhiteSpace(Translation) ? Visibility.Collapsed : Visibility.Visible;

    public bool IsActive { get => _isActive; private set => SetField(ref _isActive, value); }
    public double LineOpacity { get => _lineOpacity; private set => SetField(ref _lineOpacity, value); }
    public double BlurRadius { get => _blurRadius; private set => SetField(ref _blurRadius, value); }
    public Effect? LineBlurEffect { get => _lineBlurEffect; private set => SetField(ref _lineBlurEffect, value); }
    public double LineScale { get => _lineScale; private set => SetField(ref _lineScale, value); }
    public double LineFontSize { get => _lineFontSize; private set => SetField(ref _lineFontSize, value); }
    public double LineHeightValue { get => _lineHeightValue; private set => SetField(ref _lineHeightValue, value); }
    public double TranslationFontSize { get => _translationFontSize; private set => SetField(ref _translationFontSize, value); }
    public FontWeight LineWeight { get => _lineWeight; private set => SetField(ref _lineWeight, value); }
    public Brush LineForeground { get => _lineForeground; private set => SetField(ref _lineForeground, value); }

    /// 仅更新当前演唱行标志，避免在连续物理滚动舞台工作时覆盖像素距离算出的景深参数引发 1 帧闪烁。
    public void SetPlaybackActive(bool isPlaybackActiveLine, bool lightBackdrop)
    {
        IsActive = isPlaybackActiveLine;
        if (isPlaybackActiveLine)
        {
            LineForeground = lightBackdrop ? ActiveDarkInk : ActiveLightInk;
        }
    }

    /// 按离散行距更新景深效果（用于初始化与静态校验，内部复用统一连续光学景深曲线）。
    public void ApplyFocusDistance(int distance, bool lightBackdrop) =>
        ApplyContinuousFocus(distance, lightBackdrop, browseClearFactor: 0.0, isPlaybackActiveLine: distance == 0);

    /// 按与视野聚焦带的连续距离更新 GPU 景深（保持字号与字重稳态杜绝回流跳动；锐利行自动卸载 BlurEffect 消除离屏闪烁）。
    public void ApplyContinuousFocus(
        double signedDistance,
        bool lightBackdrop,
        double browseClearFactor = 0.0,
        bool isPlaybackActiveLine = false)
    {
        var d = Math.Abs(signedDistance);
        var clear = Math.Clamp(browseClearFactor, 0.0, 1.0);
        var focusWeight = Math.Exp(-d * d * 1.45);
        var isVisualFocal = d < 0.48;

        IsActive = isPlaybackActiveLine;
        LineWeight = FontWeights.Bold;
        LineForeground = lightBackdrop
            ? ((isPlaybackActiveLine || isVisualFocal) ? ActiveDarkInk : InactiveDarkInk)
            : ((isPlaybackActiveLine || isVisualFocal) ? ActiveLightInk : InactiveLightInk);

        // 基础字号与行高保持稳态，仅靠纯 GPU ScaleTransform 实现呼吸缩放，彻底消灭换句/滚动时的布局跳动
        LineFontSize = 26.5;
        LineHeightValue = 37.0;
        TranslationFontSize = 14.5;

        // 播放态：当前行 1.14x 突出；浏览态：视野聚焦带平滑隆起 1.08x，上下仍保持层次收束
        var playScale = d <= 0.001
            ? 1.14
            : 0.91 + 0.23 * Math.Exp(-d * 0.95);
        var browseScale = 0.92 + 0.16 * Math.Exp(-d * 0.98);
        var targetScale = Lerp(playScale, browseScale, clear);

        // 播放态当前行（含前奏等待首句与窗口边界钳制）始终保持清晰锐利，避免首句发暗发糊
        var isLockedActive = isPlaybackActiveLine && clear < 0.01;
        var playOpacity = isLockedActive
            ? 1.0
            : isPlaybackActiveLine
                ? Math.Clamp(0.76 + 0.24 * focusWeight, 0.76, 1.0)
                : (d <= 0.001
                    ? 1.00
                    : Math.Clamp(0.08 + 0.50 * Math.Exp(-d * 0.56) + 0.42 * focusWeight, 0.08, 1.0));
        var browseOpacity = Math.Clamp(0.14 + 0.46 * Math.Exp(-d * 0.56) + 0.38 * focusWeight, 0.14, 0.98);
        var targetOpacity = Lerp(playOpacity, browseOpacity, clear);

        // 播放态与滚动浏览态均持续保留光学景深虚化；当前演唱/等待行始终零模糊锐利呈现
        var playBlur = isLockedActive
            ? 0.0
            : isPlaybackActiveLine
                ? (d <= 0.38 ? 0.0 : Math.Min(4.8, Math.Pow(d - 0.38, 1.08) * 1.55))
                : (d <= 0.12 ? 0.0 : Math.Min(7.6, Math.Pow(Math.Max(0.0, d - 0.12), 1.08) * 1.85));
        var browseBlur = d <= 0.20 ? 0.0 : Math.Min(6.4, Math.Pow(Math.Max(0.0, d - 0.20), 1.06) * 1.52);
        var targetBlur = Lerp(playBlur, browseBlur, clear);
        var roundedBlur = targetBlur <= 0.08 ? 0.0 : Math.Round(targetBlur, 2);

        // 微小阈值降噪，避免高频 60fps 帧间触发无意义的属性通知
        if (Math.Abs(_lineScale - targetScale) > 0.002) LineScale = Math.Round(targetScale, 3);
        if (Math.Abs(_lineOpacity - targetOpacity) > 0.004) LineOpacity = Math.Round(targetOpacity, 3);
        if (Math.Abs(_blurRadius - roundedBlur) > 0.04 || (roundedBlur == 0.0 && _blurRadius != 0.0))
        {
            BlurRadius = roundedBlur;
        }
        UpdateBlurEffect(roundedBlur);
    }

    /// 退出正在播放大屏时卸下离屏景深 BlurEffect，释放 GPU 离屏表面。
    public void ClearBlurEffect()
    {
        if (_lineBlurEffect is not null) LineBlurEffect = null;
    }

    private void UpdateBlurEffect(double radius)
    {
        if (radius <= 0.0)
        {
            if (_lineBlurEffect is not null) LineBlurEffect = null;
            return;
        }
        // 按 0.1px 精度复用冻结 BlurEffect 实例池，消除每行独立分配与 MIL 着色器重复创建，视觉完全一致
        var tenths = Math.Clamp((int)Math.Round(radius * 10.0), 1, 100);
        var shared = SharedBlurPool.GetOrAdd(tenths, static t =>
        {
            var effect = new BlurEffect { Radius = t / 10.0, RenderingBias = RenderingBias.Performance };
            effect.Freeze();
            return effect;
        });
        if (!ReferenceEquals(_lineBlurEffect, shared))
        {
            LineBlurEffect = shared;
        }
    }

    private static double Lerp(double a, double b, double t) => a + (b - a) * t;

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }

    private void SetField<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return;
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
