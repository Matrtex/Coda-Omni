// 全站统一环形加载动画控件逻辑：按可见状态启停旋转动画，避免离屏常驻渲染。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace CodaOmni.Windows.Views.Shell;

public partial class CodaLoadingIndicator : UserControl
{
    public static readonly DependencyProperty TextProperty = DependencyProperty.Register(
        nameof(Text), typeof(string), typeof(CodaLoadingIndicator),
        new PropertyMetadata("正在加载…", OnAppearanceChanged));

    public static readonly DependencyProperty SubTextProperty = DependencyProperty.Register(
        nameof(SubText), typeof(string), typeof(CodaLoadingIndicator),
        new PropertyMetadata(string.Empty, OnAppearanceChanged));

    public static readonly DependencyProperty IsCompactProperty = DependencyProperty.Register(
        nameof(IsCompact), typeof(bool), typeof(CodaLoadingIndicator),
        new PropertyMetadata(false, OnAppearanceChanged));

    private Storyboard? _spinStoryboard;
    private bool _spinning;

    public string Text
    {
        get => (string)GetValue(TextProperty);
        set => SetValue(TextProperty, value);
    }

    public string SubText
    {
        get => (string)GetValue(SubTextProperty);
        set => SetValue(SubTextProperty, value);
    }

    public bool IsCompact
    {
        get => (bool)GetValue(IsCompactProperty);
        set => SetValue(IsCompactProperty, value);
    }

    public CodaLoadingIndicator()
    {
        InitializeComponent();
        SyncAppearance();
        Loaded += (_, _) => SyncSpinState();
        IsVisibleChanged += (_, _) => SyncSpinState();
        Unloaded += (_, _) => StopSpin();
    }

    private static void OnAppearanceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is CodaLoadingIndicator control)
        {
            control.SyncAppearance();
            control.SyncSpinState();
        }
    }

    private void SyncAppearance()
    {
        CompactPanel.Visibility = IsCompact ? Visibility.Visible : Visibility.Collapsed;
        FullPanel.Visibility = IsCompact ? Visibility.Collapsed : Visibility.Visible;
        CompactLabel.Text = Text ?? string.Empty;
        FullLabel.Text = Text ?? string.Empty;
        FullSubLabel.Text = SubText ?? string.Empty;
        FullSubLabel.Visibility = string.IsNullOrWhiteSpace(SubText) ? Visibility.Collapsed : Visibility.Visible;
    }

    private void SyncSpinState()
    {
        if (IsLoaded && IsVisible) StartSpin();
        else StopSpin();
    }

    private void StartSpin()
    {
        StopSpin();
        var target = IsCompact ? CompactSpinnerRotate : FullSpinnerRotate;
        var anim = new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(900))
        {
            RepeatBehavior = RepeatBehavior.Forever,
        };
        Storyboard.SetTarget(anim, target);
        Storyboard.SetTargetProperty(anim, new PropertyPath(RotateTransform.AngleProperty));
        _spinStoryboard = new Storyboard();
        _spinStoryboard.Children.Add(anim);
        _spinStoryboard.Begin(this, isControllable: true);
        _spinning = true;
    }

    private void StopSpin()
    {
        if (!_spinning || _spinStoryboard is null) return;
        _spinStoryboard.Stop(this);
        _spinStoryboard = null;
        _spinning = false;
    }
}
