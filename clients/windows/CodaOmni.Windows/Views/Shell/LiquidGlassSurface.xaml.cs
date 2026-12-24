// 全应用唯一液态玻璃组件后台逻辑：统一承接实时取景折射、深浅双套单一光学参数与 iOS 连续曲率裁剪，所有玻璃组件全部复用此类。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class LiquidGlassSurface : UserControl
{
    public static readonly DependencyProperty CornerRadiusProperty =
        DependencyProperty.Register(nameof(CornerRadius), typeof(double), typeof(LiquidGlassSurface),
            new PropertyMetadata(16.0, OnAppearanceChanged));

    public static readonly DependencyProperty VariantProperty =
        DependencyProperty.Register(nameof(Variant), typeof(LiquidGlassVariant), typeof(LiquidGlassSurface),
            new PropertyMetadata(LiquidGlassVariant.Pill, OnAppearanceChanged));

    public static readonly DependencyProperty IsLightThemeProperty =
        DependencyProperty.Register(nameof(IsLightTheme), typeof(bool), typeof(LiquidGlassSurface),
            new PropertyMetadata(false, OnAppearanceChanged));

    public static readonly DependencyProperty IsGlassActiveProperty =
        DependencyProperty.Register(nameof(IsGlassActive), typeof(bool), typeof(LiquidGlassSurface),
            new PropertyMetadata(false, OnAppearanceChanged));

    public static readonly DependencyProperty BackdropSourceProperty =
        DependencyProperty.Register(nameof(BackdropSource), typeof(FrameworkElement), typeof(LiquidGlassSurface),
            new PropertyMetadata(null, OnBackdropSourceChanged));

    public static readonly DependencyProperty PressGlowProperty =
        DependencyProperty.Register(nameof(PressGlow), typeof(double), typeof(LiquidGlassSurface),
            new PropertyMetadata(0.0, OnPressGlowChanged));

    private LightLiquidGlassEffect? _lightLensEffect;
    private VisualBrush? _liquidBackdropBrush;
    private BlurEffect? _frostedBackdropBlur;
    private FrameworkElement? _manualBackdropSource;
    private double _lastClipW = -1;
    private double _lastClipH = -1;
    private double _lastClipR = -1;
    private double _lastShadowMinDim = -1;
    private bool? _lastShadowLight;
    private LiquidGlassVariant? _lastShadowVariant;
    private bool? _lastLensLight;
    private bool _lastLensHasBackdrop;
    private Rect _lastViewbox = Rect.Empty;

    public double CornerRadius
    {
        get => (double)GetValue(CornerRadiusProperty);
        set => SetValue(CornerRadiusProperty, value);
    }

    public LiquidGlassVariant Variant
    {
        get => (LiquidGlassVariant)GetValue(VariantProperty);
        set => SetValue(VariantProperty, value);
    }

    public bool IsLightTheme
    {
        get => (bool)GetValue(IsLightThemeProperty);
        set => SetValue(IsLightThemeProperty, value);
    }

    public bool IsGlassActive
    {
        get => (bool)GetValue(IsGlassActiveProperty);
        set => SetValue(IsGlassActiveProperty, value);
    }

    /// 可选实时背景取景源（如卡片封面图、工作区背景容器）；设置后自动启用与底部播放胶囊完全一致的实时折射与高斯磨砂。
    public FrameworkElement? BackdropSource
    {
        get => (FrameworkElement?)GetValue(BackdropSourceProperty);
        set => SetValue(BackdropSourceProperty, value);
    }

    /// 悬停或点触时的径向弥散光强度（0.0 ~ 1.0，实时传入 ps_3_0 物理着色器）。
    public double PressGlow
    {
        get => (double)GetValue(PressGlowProperty);
        set => SetValue(PressGlowProperty, value);
    }

    /// 浮层展开或收起缩放动画期间暂挂取景框更新，避免 TranslatePoint 采到缩放/过冲中间态坐标导致展开后背景闪烁跳变。
    public bool SuspendBackdropSync { get; set; }

    private FrameworkElement? ActiveBackdropSource => BackdropSource ?? _manualBackdropSource;

    public LiquidGlassSurface()
    {
        InitializeComponent();
        Loaded += (_, _) =>
        {
            RefreshVisual();
            ScheduleBackdropSync();
        };
        SizeChanged += (_, _) =>
        {
            UpdateClipAndShadowForSize();
            if (ActiveBackdropSource is { } src) SyncBackdrop(src);
        };
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible)
            {
                RefreshVisual();
                ScheduleBackdropSync();
            }
            else
            {
                ReleaseGpuResources(dropInstances: false);
            }
        };
        Unloaded += (_, _) => ReleaseGpuResources(dropInstances: true);
        RefreshVisual();
    }

    private static void OnAppearanceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidGlassSurface surface) surface.RefreshVisual();
    }

    private static void OnBackdropSourceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidGlassSurface surface)
        {
            surface.RefreshVisual();
            surface.ScheduleBackdropSync();
        }
    }

    private static void OnPressGlowChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not LiquidGlassSurface surface) return;
        var glow = Math.Clamp((double)e.NewValue, 0.0, 1.0);
        if (surface._lightLensEffect is not null && surface._lastLensHasBackdrop && surface.ActualWidth > 1 && surface.ActualHeight > 1)
        {
            surface._lightLensEffect.UpdateBounds(surface.ActualWidth, surface.ActualHeight, surface.CornerRadius, surface.IsLightTheme, glow);
        }
        surface.StandalonePressGlowRect.Opacity = surface._lastLensHasBackdrop ? 0.0 : glow;
    }

    private void ScheduleBackdropSync()
    {
        if (!IsGlassActive || !IsVisible || SuspendBackdropSync || ActiveBackdropSource is null) return;
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
        {
            if (IsVisible && !SuspendBackdropSync && ActiveBackdropSource is { } src) SyncBackdrop(src);
        });
    }

    private void ReleaseGpuResources(bool dropInstances)
    {
        LiveLensHost.Visibility = Visibility.Collapsed;
        LiveLensHost.Effect = null;
        FrostedBackdropRect.Fill = null;
        FrostedBackdropRect.Effect = null;
        if (_liquidBackdropBrush is not null)
        {
            _liquidBackdropBrush.Visual = null;
        }
        ShadowPlate.Effect = null;
        _lastLensHasBackdrop = false;
        _lastLensLight = null;
        _lastShadowLight = null;
        _lastShadowVariant = null;
        _lastShadowMinDim = -1;
        _lastViewbox = Rect.Empty;
        if (dropInstances)
        {
            _lightLensEffect = null;
            _liquidBackdropBrush = null;
            _frostedBackdropBlur = null;
        }
    }

    private double ResolveEffectiveBlurRadius(LiquidGlassOpticalSpec spec) =>
        Variant == LiquidGlassVariant.Panel ? Math.Max(spec.BackdropBlurRadius, 26.0) : spec.BackdropBlurRadius;

    private double ResolveEffectiveBlurBleed(LiquidGlassOpticalSpec spec) =>
        Variant == LiquidGlassVariant.Panel ? Math.Max(spec.BlurBleedPx, 36.0) : spec.BlurBleedPx;

    /// 精确同步实时背景取景框与浅色 GPU 光学折射参数（供外部滚动/窗口缩放时实时刷新）。
    public void SyncBackdrop(FrameworkElement backdropSource)
    {
        _manualBackdropSource = backdropSource;
        if (!IsGlassActive || !IsVisible || SuspendBackdropSync) return;

        var w = ActualWidth;
        var h = ActualHeight;
        if (w <= 1 || h <= 1) return;
        if (backdropSource.ActualWidth <= 1 || backdropSource.ActualHeight <= 1) return;
        if (PresentationSource.FromVisual(this) is null || PresentationSource.FromVisual(backdropSource) is null) return;

        var spec = LiquidGlassMaterial.GetSpec(IsLightTheme);
        var bleed = ResolveEffectiveBlurBleed(spec);
        var switchedToLive = !_lastLensHasBackdrop;
        EnsureLiveLensConfigured(spec, hasLiveBackdrop: true);
        if (switchedToLive)
        {
            var light = IsLightTheme;
            var variant = Variant;
            GlassFaceRect.Fill = LiquidGlassMaterial.CreateFaceBrush(light, variant, hasLiveBackdrop: true);
            SheenRect.Fill = LiquidGlassMaterial.CreateSheenBrush(light, variant, hasLiveBackdrop: true);
            StandalonePressGlowRect.Opacity = 0.0;
            GlassEdge.BorderBrush = LiquidGlassMaterial.CreateEdgeBrush(light, variant, hasLiveBackdrop: true);
            GlassEdge.BorderThickness = LiquidGlassMaterial.ResolveEdgeThickness(light, variant, hasLiveBackdrop: true);
        }
        UpdateClipAndShadowForSize();

        try
        {
            var origin = TranslatePoint(new Point(0, 0), backdropSource);
            var nextBox = new Rect(
                origin.X - bleed,
                origin.Y - bleed,
                w + bleed * 2.0,
                h + bleed * 2.0);
            _liquidBackdropBrush ??= new VisualBrush { ViewboxUnits = BrushMappingMode.Absolute, Stretch = Stretch.Fill };
            if (!ReferenceEquals(FrostedBackdropRect.Fill, _liquidBackdropBrush))
            {
                FrostedBackdropRect.Fill = _liquidBackdropBrush;
            }
            if (!ReferenceEquals(_liquidBackdropBrush.Visual, backdropSource))
            {
                _liquidBackdropBrush.Visual = backdropSource;
            }
            if (_lastViewbox.IsEmpty ||
                Math.Abs(_lastViewbox.X - nextBox.X) > 0.25 ||
                Math.Abs(_lastViewbox.Y - nextBox.Y) > 0.25 ||
                Math.Abs(_lastViewbox.Width - nextBox.Width) > 0.25 ||
                Math.Abs(_lastViewbox.Height - nextBox.Height) > 0.25)
            {
                _lastViewbox = nextBox;
                _liquidBackdropBrush.Viewbox = nextBox;
            }
        }
        catch
        {
            // 忽略视觉树尚未挂载完成时的坐标换算异常
        }
    }

    private void RefreshVisual()
    {
        if (!IsGlassActive)
        {
            GlassRoot.Visibility = Visibility.Collapsed;
            ReleaseGpuResources(dropInstances: false);
            return;
        }
        if (!IsVisible)
        {
            GlassRoot.Visibility = Visibility.Visible;
            ReleaseGpuResources(dropInstances: false);
            return;
        }
        GlassRoot.Visibility = Visibility.Visible;

        var light = IsLightTheme;
        var variant = Variant;
        var spec = LiquidGlassMaterial.GetSpec(light);
        var hasLiveBackdrop = ActiveBackdropSource is not null && variant != LiquidGlassVariant.FeatheredNav;

        EnsureLiveLensConfigured(spec, hasLiveBackdrop);
        UpdateClipAndShadowForSize();

        GlassFaceRect.Fill = LiquidGlassMaterial.CreateFaceBrush(light, variant, hasLiveBackdrop);
        SheenRect.Fill = LiquidGlassMaterial.CreateSheenBrush(light, variant, hasLiveBackdrop);
        StandalonePressGlowRect.Fill = LiquidGlassMaterial.CreatePressGlowBrush(light);
        StandalonePressGlowRect.Opacity = hasLiveBackdrop ? 0.0 : Math.Clamp(PressGlow, 0.0, 1.0);
        GrainRect.Opacity = variant == LiquidGlassVariant.FeatheredNav && !light
            ? spec.GrainOpacity * 0.64
            : spec.GrainOpacity;
        GlassEdge.BorderBrush = LiquidGlassMaterial.CreateEdgeBrush(light, variant, hasLiveBackdrop);
        GlassEdge.BorderThickness = LiquidGlassMaterial.ResolveEdgeThickness(light, variant, hasLiveBackdrop);

        if (hasLiveBackdrop && ActiveBackdropSource is { } src)
        {
            SyncBackdrop(src);
        }
    }

    private void EnsureLiveLensConfigured(LiquidGlassOpticalSpec spec, bool hasLiveBackdrop)
    {
        if (!hasLiveBackdrop)
        {
            if (_lastLensHasBackdrop || LiveLensHost.Visibility != Visibility.Collapsed)
            {
                LiveLensHost.Visibility = Visibility.Collapsed;
                LiveLensHost.Effect = null;
                FrostedBackdropRect.Fill = null;
                FrostedBackdropRect.Effect = null;
                if (_liquidBackdropBrush is not null) _liquidBackdropBrush.Visual = null;
                _lastLensHasBackdrop = false;
                _lastViewbox = Rect.Empty;
            }
            return;
        }

        if (!_lastLensHasBackdrop || _lastLensLight != spec.IsLight)
        {
            LiveLensHost.Visibility = Visibility.Visible;
            var bleed = ResolveEffectiveBlurBleed(spec);
            var blur = ResolveEffectiveBlurRadius(spec);
            var targetMargin = new Thickness(-bleed);
            if (FrostedBackdropRect.Margin != targetMargin) FrostedBackdropRect.Margin = targetMargin;
            _frostedBackdropBlur ??= new BlurEffect { Radius = blur, RenderingBias = RenderingBias.Performance };
            if (Math.Abs(_frostedBackdropBlur.Radius - blur) > 0.01)
            {
                _frostedBackdropBlur.Radius = blur;
            }
            if (!ReferenceEquals(FrostedBackdropRect.Effect, _frostedBackdropBlur))
            {
                FrostedBackdropRect.Effect = _frostedBackdropBlur;
            }

            if (spec.UsesLightLensShader)
            {
                _lightLensEffect ??= new LightLiquidGlassEffect();
                if (ActualWidth > 1 && ActualHeight > 1)
                {
                    _lightLensEffect.UpdateBounds(ActualWidth, ActualHeight, CornerRadius, spec.IsLight, PressGlow);
                }
                LiveLensHost.Effect = _lightLensEffect;
            }
            else
            {
                LiveLensHost.Effect = null;
            }

            _lastLensHasBackdrop = true;
            _lastLensLight = spec.IsLight;
        }
    }

    private void UpdateClipAndShadowForSize()
    {
        if (!IsGlassActive) return;
        var w = ActualWidth;
        var h = ActualHeight;
        var r = Math.Max(0.0, CornerRadius);
        var minDim = (w > 1 && h > 1) ? Math.Min(w, h) : Math.Max(34.0, r * 2.0);
        var clampedR = (w > 1 && h > 1) ? Math.Min(r, minDim * 0.5) : r;

        var plateR = Math.Max(0.0, clampedR - 0.5);
        if (Math.Abs(ShadowPlate.CornerRadius - plateR) > 0.05) ShadowPlate.CornerRadius = plateR;
        if (Math.Abs(GlassEdge.CornerRadius - clampedR) > 0.05) GlassEdge.CornerRadius = clampedR;

        if (_lastShadowLight != IsLightTheme ||
            _lastShadowVariant != Variant ||
            Math.Abs(_lastShadowMinDim - minDim) > 1.0)
        {
            ShadowPlate.Visibility = Visibility.Visible;
            _lastShadowLight = IsLightTheme;
            _lastShadowVariant = Variant;
            _lastShadowMinDim = minDim;
            ShadowPlate.Background = LiquidGlassMaterial.CreateShadowPlateBrush(IsLightTheme, Variant);
            ShadowPlate.Effect = LiquidGlassMaterial.CreateElevationShadow(IsLightTheme, Variant, minDim);
        }

        if (w > 1 && h > 1 &&
            (Math.Abs(w - _lastClipW) > 0.25 || Math.Abs(h - _lastClipH) > 0.25 || Math.Abs(clampedR - _lastClipR) > 0.25))
        {
            _lastClipW = w;
            _lastClipH = h;
            _lastClipR = clampedR;
            GlassClipHost.Clip = IosSquircleGeometry.Create(w, h, clampedR);
            if (_lightLensEffect is not null && LiveLensHost.Effect is not null)
            {
                _lightLensEffect.UpdateBounds(w, h, clampedR, IsLightTheme, PressGlow);
            }
        }
    }
}
