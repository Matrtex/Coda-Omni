// Windows 正在播放沉浸舞台后台逻辑：朦胧颗粒光幕自适应对比、视野上移对称虚化歌词滚动定位与歌曲评论切换交互。

using System.Collections.Specialized;
using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class NowPlayingPageView : UserControl
{
    private static readonly Brush ActiveModeBgDark = CreateFrozenBrush(0x28, 0xFF, 0xFF, 0xFF);
    private static readonly Brush ActiveModeBgLight = CreateFrozenBrush(0x18, 0x14, 0x16, 0x20);
    private static readonly Brush ActiveSortBgDark = CreateFrozenBrush(0x2C, 0xFF, 0xFF, 0xFF);
    private static readonly Brush ActiveSortBgLight = CreateFrozenBrush(0x1C, 0x14, 0x16, 0x20);

    private MainViewModel? _boundVm;
    private readonly Stopwatch _scrollClock = new();
    private readonly DispatcherTimer _manualResumeTimer = new();
    private double _scrollFrom;
    private double _scrollTarget;
    private bool _scrollAnimating;
    private bool _isManualBrowsing;
    private int _lastManualFocusIdx = -1;
    private string _activeRightMode = "lyrics";

    private MainViewModel? Vm => DataContext as MainViewModel;

    public NowPlayingPageView()
    {
        InitializeComponent();
        AdaptiveContrast.ApplyToHost(StageRoot, isBrightBackdrop: false);
        _manualResumeTimer.Interval = TimeSpan.FromSeconds(3.2);
        _manualResumeTimer.Tick += OnManualBrowseResumeTick;
        DataContextChanged += OnDataContextChanged;
        IsVisibleChanged += OnStageIsVisibleChanged;
        Unloaded += (_, _) =>
        {
            _manualResumeTimer.Stop();
            DetachScrollAnimation();
        };
    }

    /// 供主窗口切换与预览抓图使用，统一驱动歌词 / 评论 / 待播清单右栏状态。
    public void SelectRightPanelMode(string mode, bool animate = true)
    {
        _activeRightMode = mode;
        LyricsStagePanel.Visibility = mode == "lyrics" ? Visibility.Visible : Visibility.Collapsed;
        CommentsStagePanel.Visibility = mode == "comments" ? Visibility.Visible : Visibility.Collapsed;
        QueueStagePanel.Visibility = mode == "queue" ? Visibility.Visible : Visibility.Collapsed;

        var light = Vm?.IsStageBrightBackdrop == true;
        var activeBg = light ? ActiveModeBgLight : ActiveModeBgDark;
        BtnModeLyrics.Background = mode == "lyrics" ? activeBg : Brushes.Transparent;
        BtnModeComments.Background = mode == "comments" ? activeBg : Brushes.Transparent;
        BtnModeQueue.Background = mode == "queue" ? activeBg : Brushes.Transparent;

        FrameworkElement shown = mode switch
        {
            "comments" => CommentsStagePanel,
            "queue" => QueueStagePanel,
            _ => LyricsStagePanel
        };
        if (animate)
        {
            var fade = new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(220))
            {
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            };
            shown.BeginAnimation(OpacityProperty, fade);
        }
        else
        {
            shown.BeginAnimation(OpacityProperty, null);
            shown.Opacity = 1.0;
        }

        if (mode == "lyrics" && Vm is { ActiveLyricIndex: >= 0 })
        {
            ClearManualLyricsBrowse(recenter: false);
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: !animate));
        }
        else if (mode == "comments" && Vm is not null && Vm.Comments.Count == 0 && !Vm.IsLoadingComments)
        {
            _ = Vm.LoadCommentsForCurrentSongAsync();
        }
    }

    /// 立即将当前激活歌词精准定位至视野上半约 38% 处的最佳阅读聚焦带。
    public void ScrollLyricIntoFocusImmediate()
    {
        if (Vm is { ActiveLyricIndex: >= 0 })
        {
            ClearManualLyricsBrowse(recenter: false);
            ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: true);
        }
    }

    private void OnStageIsVisibleChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (!IsVisible)
        {
            QualityPicker.Close(instant: true);
            // 收起大屏时同步重置右栏回到默认歌词态，避免下次展开仍停留在上次打开的评论/队列页
            if (_activeRightMode != "lyrics") SelectRightPanelMode("lyrics", animate: false);
            return;
        }
        // 每次展开播放大屏均重置评论/队列面板，回归纯净同步歌词视图
        if (_activeRightMode != "lyrics") SelectRightPanelMode("lyrics", animate: false);
        UpdateLoopModeVisuals();
        if (Vm is { ActiveLyricIndex: >= 0 })
        {
            ClearManualLyricsBrowse(recenter: false);
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: true));
        }
    }

    private void OnStagePreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (!QualityPicker.IsOpen) return;
        if (e.OriginalSource is DependencyObject src && (IsDescendantOf(src, QualityPicker) || IsDescendantOf(src, StageQualityBadge)))
        {
            return;
        }
        QualityPicker.Close();
    }

    private static bool IsDescendantOf(DependencyObject node, DependencyObject ancestor)
    {
        var cur = node;
        while (cur is not null)
        {
            if (ReferenceEquals(cur, ancestor)) return true;
            cur = VisualTreeHelper.GetParent(cur);
        }
        return false;
    }

    private void OnLyricsViewportSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (IsVisible && _activeRightMode == "lyrics" && Vm is { ActiveLyricIndex: >= 0 } && !_isManualBrowsing)
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: true));
        }
    }

    private void OnDataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged -= OnVmPropertyChanged;
            _boundVm.ActiveLyricIndexChanged -= OnActiveLyricIndexChanged;
            _boundVm.LyricLines.CollectionChanged -= OnLyricLinesChanged;
        }
        _boundVm = DataContext as MainViewModel;
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged += OnVmPropertyChanged;
            _boundVm.ActiveLyricIndexChanged += OnActiveLyricIndexChanged;
            _boundVm.LyricLines.CollectionChanged += OnLyricLinesChanged;
            ApplyStageContrastPolarity(_boundVm.IsStageBrightBackdrop);
            UpdateCommentSortVisuals();
            UpdateLoopModeVisuals();
        }
    }

    private void OnLyricLinesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        if (IsVisible && _activeRightMode == "lyrics" && _boundVm is { ActiveLyricIndex: >= 0 })
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(_boundVm.ActiveLyricIndex, instant: true));
        }
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (_boundVm is null) return;
        if (e.PropertyName is nameof(MainViewModel.IsStageBrightBackdrop) or nameof(MainViewModel.StageBackdropLuminance))
        {
            Dispatcher.BeginInvoke(() => ApplyStageContrastPolarity(_boundVm.IsStageBrightBackdrop));
        }
        else if (e.PropertyName == nameof(MainViewModel.CommentSort))
        {
            Dispatcher.BeginInvoke(() =>
            {
                UpdateCommentSortVisuals();
                CommentsScrollViewer?.ScrollToVerticalOffset(0);
            });
        }
        else if (e.PropertyName == nameof(MainViewModel.CurrentSong))
        {
            Dispatcher.BeginInvoke(() =>
            {
                CommentsScrollViewer?.ScrollToVerticalOffset(0);
                ClearManualLyricsBrowse(recenter: false);
            });
        }
        else if (e.PropertyName == nameof(MainViewModel.LoopModeKey))
        {
            Dispatcher.BeginInvoke(UpdateLoopModeVisuals);
        }
        else if (e.PropertyName == nameof(MainViewModel.IsPlaying) && _boundVm.IsPlaying && _isManualBrowsing)
        {
            Dispatcher.BeginInvoke(() => ClearManualLyricsBrowse(recenter: true));
        }
    }

    /// 复用统一 AdaptiveContrast 动态对比度组件刷新舞台所有白/墨自适应文本、评论、队列、输入框与光幕层次。
    private void ApplyStageContrastPolarity(bool bright)
    {
        var lum = _boundVm?.StageBackdropLuminance ?? (bright ? 0.88 : 0.16);
        AdaptiveContrast.ApplyToHost(StageRoot, bright ? Math.Max(lum, AdaptiveContrast.BrightBackdropThreshold) : Math.Min(lum, 0.30));
        var palette = AdaptiveContrast.ResolvePalette(bright ? Math.Max(lum, AdaptiveContrast.BrightBackdropThreshold) : 0.16);

        StageGrainLayer.Fill = bright ? FilmGrainHelper.LightBackdropGrainBrush : FilmGrainHelper.SubtleGrainBrush;
        StageGrainLayer.Opacity = bright ? 0.036 : 0.046;

        if (bright)
        {
            StageBackdropScrim.Background = new LinearGradientBrush(
                new GradientStopCollection
                {
                    new(Color.FromArgb(0xA4, 0xF4, 0xF6, 0xFB), 0.0),
                    new(Color.FromArgb(0xBA, 0xEB, 0xEE, 0xF7), 0.52),
                    new(Color.FromArgb(0xCE, 0xE4, 0xE8, 0xF4), 1.0),
                },
                new Point(0, 0),
                new Point(1, 1));
            ApplyChromeBrushes(palette.InkPrimary, palette.InkSecondary, palette.InkMuted, palette.Surface, CreateFrozenBrush(0x38, 0x14, 0x16, 0x20));
        }
        else
        {
            StageBackdropScrim.Background = new LinearGradientBrush(
                new GradientStopCollection
                {
                    new(Color.FromArgb(0x3C, 0x11, 0x13, 0x1C), 0.0),
                    new(Color.FromArgb(0x56, 0x0F, 0x11, 0x1A), 0.50),
                    new(Color.FromArgb(0x7A, 0x0B, 0x0D, 0x14), 1.0),
                },
                new Point(0, 0),
                new Point(1, 1));
            ApplyChromeBrushes(palette.InkPrimary, palette.InkSecondary, palette.InkMuted, palette.SurfaceStrong, CreateFrozenBrush(0x48, 0xFF, 0xFF, 0xFF));
        }
        SelectRightPanelMode(_activeRightMode, animate: false);
        UpdateCommentSortVisuals();
        UpdateLoopModeVisuals();
    }

    private void UpdateLoopModeVisuals()
    {
        if (Vm is null) return;
        var light = Vm.IsStageBrightBackdrop;
        var activeBg = light ? ActiveModeBgLight : ActiveModeBgDark;
        var activeStroke = light ? CreateFrozenBrush(0xF2, 0x14, 0x16, 0x20) : CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
        var idleStroke = light ? CreateFrozenBrush(0x88, 0x18, 0x1B, 0x28) : CreateFrozenBrush(0x96, 0xFF, 0xFF, 0xFF);

        BtnStageShuffle.Background = Vm.IsShuffleActive ? activeBg : Brushes.Transparent;
        StageShuffleIcon.Stroke = Vm.IsShuffleActive ? activeStroke : idleStroke;

        BtnStageRepeat.Background = Vm.IsRepeatActive ? activeBg : Brushes.Transparent;
        StageRepeatIcon.Stroke = Vm.IsRepeatActive ? activeStroke : idleStroke;
    }

    private void ApplyChromeBrushes(Brush ink, Brush sub, Brush muted, Brush badgeBg, Brush grabberBg)
    {
        StageSongTitle.Foreground = ink;
        StageSongSubtitle.Foreground = sub;
        StagePositionText.Foreground = muted;
        StageDurationText.Foreground = muted;
        StagePlatformText.Foreground = muted;
        StageOffsetText.Foreground = muted;
        StageQualityBadge.Background = badgeBg;
        StageQualityText.Foreground = ink;
        StageQualityChevron.Stroke = sub;
        CommentsBadgeBorder.Background = badgeBg;
        CommentsBadgeText.Foreground = ink;
        CommentsHeaderCount.Foreground = muted;
        StageGrabberPill.Background = grabberBg;
        StageCloseChevron.Stroke = sub;
        StageSleepIcon.Stroke = sub;
        StageShuffleIcon.Stroke = sub;
        StageRepeatIcon.Stroke = sub;
        StagePrevIcon.Fill = ink;
        StagePlayPauseIcon.Fill = ink;
        StageNextIcon.Fill = ink;
        StageVolLowIcon.Fill = muted;
        StageVolHighIcon.Stroke = muted;
        StageCommentsIcon.Stroke = sub;
        StageQueueIcon.Stroke = sub;
        StageLyricsIcon.Stroke = ink;
        EmptyLyricsText.Foreground = sub;
        CommentsHeaderTitle.Foreground = ink;
        CommentsSortLabel.Foreground = muted;
        QueueHeaderTitle.Foreground = ink;
        QueueCountText.Foreground = muted;
    }

    private void UpdateCommentSortVisuals()
    {
        var isHot = !string.Equals(Vm?.CommentSort, "latest", StringComparison.OrdinalIgnoreCase);
        var light = Vm?.IsStageBrightBackdrop == true;
        var activeBg = light ? ActiveSortBgLight : ActiveSortBgDark;
        var activeFg = light ? CreateFrozenBrush(0xF2, 0x14, 0x16, 0x20) : CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
        var idleFg = light ? CreateFrozenBrush(0x96, 0x18, 0x1B, 0x28) : CreateFrozenBrush(0xA6, 0xFF, 0xFF, 0xFF);

        BtnSortHot.Background = isHot ? activeBg : Brushes.Transparent;
        BtnSortHot.Foreground = isHot ? activeFg : idleFg;
        BtnSortHot.FontWeight = isHot ? FontWeights.SemiBold : FontWeights.Normal;

        BtnSortLatest.Background = isHot ? Brushes.Transparent : activeBg;
        BtnSortLatest.Foreground = isHot ? idleFg : activeFg;
        BtnSortLatest.FontWeight = isHot ? FontWeights.Normal : FontWeights.SemiBold;
    }

    private void OnActiveLyricIndexChanged(int activeIdx)
    {
        if (activeIdx < 0 || LyricsStagePanel.Visibility != Visibility.Visible) return;
        if (_isManualBrowsing) return;
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(activeIdx, instant: false));
    }

    private void ScrollLyricIntoFocus(int index, bool instant)
    {
        if (LyricsItemsControl.ItemContainerGenerator.ContainerFromIndex(index) is not FrameworkElement container)
        {
            return;
        }
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1) return;
        try
        {
            var pt = container.TranslatePoint(new Point(0, 0), LyricsItemsControl);
            // 将当前演唱行稳妥定位在视野上半约 38% 处：上方展示数行向外渐进模糊的已唱歌词，下方展示渐进模糊的待唱歌词
            var desired = Math.Max(0.0, pt.Y - viewportH * 0.38 + container.ActualHeight * 0.5);
            var clamped = Math.Min(desired, LyricsScrollViewer.ScrollableHeight);
            if (instant)
            {
                DetachScrollAnimation();
                LyricsScrollViewer.ScrollToVerticalOffset(clamped);
                return;
            }
            _scrollFrom = LyricsScrollViewer.VerticalOffset;
            _scrollTarget = clamped;
            if (Math.Abs(_scrollTarget - _scrollFrom) < 1.5) return;
            _scrollClock.Restart();
            if (!_scrollAnimating)
            {
                _scrollAnimating = true;
                CompositionTarget.Rendering += OnSmoothScrollFrame;
            }
        }
        catch
        {
            // 忽略隐藏态坐标换算异常
        }
    }

    private void OnSmoothScrollFrame(object? sender, EventArgs e)
    {
        if (!_scrollAnimating) return;
        var t = Math.Clamp(_scrollClock.Elapsed.TotalMilliseconds / 480.0, 0.0, 1.0);
        // iOS 流畅减速曲线（EaseOutQuart）
        var ease = 1.0 - Math.Pow(1.0 - t, 3.8);
        LyricsScrollViewer.ScrollToVerticalOffset(_scrollFrom + (_scrollTarget - _scrollFrom) * ease);
        if (t >= 1.0) DetachScrollAnimation();
    }

    private void DetachScrollAnimation()
    {
        if (_scrollAnimating)
        {
            CompositionTarget.Rendering -= OnSmoothScrollFrame;
            _scrollAnimating = false;
        }
    }

    private void OnLyricsManualScroll(object sender, MouseWheelEventArgs e)
    {
        DetachScrollAnimation();
        _isManualBrowsing = true;
        _manualResumeTimer.Stop();
        _manualResumeTimer.Start();
    }

    private void OnLyricsScrollChanged(object sender, ScrollChangedEventArgs e)
    {
        if (!_isManualBrowsing || _scrollAnimating || Vm is null) return;
        if (Math.Abs(e.VerticalChange) < 0.25) return;
        UpdateManualScrollFocusLine();
    }

    private void UpdateManualScrollFocusLine()
    {
        if (Vm is null || LyricsItemsControl.Items.Count == 0) return;
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1) return;
        var focalY = LyricsScrollViewer.VerticalOffset + viewportH * 0.38;

        var bestIdx = -1;
        var bestDist = double.MaxValue;
        var currentDist = double.MaxValue;
        for (var i = 0; i < LyricsItemsControl.Items.Count; i++)
        {
            if (LyricsItemsControl.ItemContainerGenerator.ContainerFromIndex(i) is not FrameworkElement container) continue;
            try
            {
                var pt = container.TranslatePoint(new Point(0, 0), LyricsItemsControl);
                var centerY = pt.Y + container.ActualHeight * 0.5;
                var dist = Math.Abs(centerY - focalY);
                if (i == _lastManualFocusIdx) currentDist = dist;
                if (dist < bestDist)
                {
                    bestDist = dist;
                    bestIdx = i;
                }
            }
            catch
            {
                // 忽略容器卸载瞬间坐标异常
            }
        }
        // 加入 6px 迟滞保护，杜绝焦点行字号放大时在临界点产生微小抖动
        if (bestIdx >= 0 && (bestIdx != _lastManualFocusIdx) && (bestDist + 6.0 < currentDist || _lastManualFocusIdx < 0))
        {
            _lastManualFocusIdx = bestIdx;
            Vm.SetManualLyricFocusIndex(bestIdx);
        }
    }

    private void OnManualBrowseResumeTick(object? sender, EventArgs e)
    {
        _manualResumeTimer.Stop();
        // 仅在正在播放时自动平滑回弹到演唱行；暂停状态下保留用户手动滚动聚焦行方便自由阅读
        if (Vm is { IsPlaying: true })
        {
            ClearManualLyricsBrowse(recenter: true);
        }
    }

    private void ClearManualLyricsBrowse(bool recenter)
    {
        _manualResumeTimer.Stop();
        _isManualBrowsing = false;
        _lastManualFocusIdx = -1;
        Vm?.SetManualLyricFocusIndex(null);
        if (recenter && Vm is { ActiveLyricIndex: >= 0 } && LyricsStagePanel.Visibility == Visibility.Visible)
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: false));
        }
    }

    private void OnLyricRowClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: LyricLineItem line })
        {
            ClearManualLyricsBrowse(recenter: false);
            Vm.SeekToMs(line.StartMs);
        }
    }

    private void OnStageScrubStarted() => Vm?.BeginScrub();
    private void OnStageScrubPreview(double seconds) => Vm?.PreviewScrubMs((long)(seconds * 1000.0));
    private void OnStageScrubCommitted(double seconds) => Vm?.EndScrubMs((long)(seconds * 1000.0));
    private void OnStageEmptyTrackClicked() => Vm?.NotifyEmptyTrackInteraction();

    /// 提供背景光幕元素给全应用统一 LiquidGlassSurface（如音质浮层、轻提示）做实时折射采样。
    public FrameworkElement StageBackdropElement => StageBokehCacheHost;

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => Vm?.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayPreviousAsync(); }
    private async void OnNextClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayNextAsync(true); }
    private void OnLikeClick(object sender, RoutedEventArgs e) => Vm?.ToggleLikeCurrent();
    private void OnToggleShuffleClick(object sender, RoutedEventArgs e) => Vm?.ToggleShuffleMode();
    private void OnCycleRepeatClick(object sender, RoutedEventArgs e) => Vm?.CycleRepeatMode();
    private void OnCycleSleepClick(object sender, RoutedEventArgs e) => Vm?.CycleSleepTimer();
    private void OnLyricOffsetMinus(object sender, RoutedEventArgs e) => Vm?.AdjustLyricOffset(-500);
    private void OnLyricOffsetPlus(object sender, RoutedEventArgs e) => Vm?.AdjustLyricOffset(500);

    private void OnStageVolumeMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (Vm is null || e.Delta == 0) return;
        Vm.AdjustVolumeByDelta(e.Delta > 0 ? 0.05 : -0.05);
        e.Handled = true;
    }

    private void OnSelectModeClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string mode }) return;
        // 再次点击已展开的评论或队列按钮时平滑收起并回到默认同步歌词视图
        var nextMode = mode != "lyrics" && _activeRightMode == mode ? "lyrics" : mode;
        SelectRightPanelMode(nextMode, animate: true);
    }
    private void OnCommentInputTextChanged(object sender, TextChangedEventArgs e) => CommentPlaceholder.Visibility = string.IsNullOrEmpty(CommentInputBox.Text) ? Visibility.Visible : Visibility.Collapsed;
    private void OnCommentInputKeyDown(object sender, KeyEventArgs e) { if (e.Key == Key.Enter) { SubmitCommentNote(); e.Handled = true; } }
    private void OnSubmitCommentClick(object sender, RoutedEventArgs e) => SubmitCommentNote();
    private void OnStageClearQueueClick(object sender, RoutedEventArgs e) => Vm?.ClearPlayQueue();

    private async void OnCommentSortClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Tag: string sort }) return;
        await Vm.SwitchCommentSortAsync(sort);
        UpdateCommentSortVisuals();
    }

    private void SubmitCommentNote()
    {
        if (Vm is null || string.IsNullOrWhiteSpace(CommentInputBox.Text)) return;
        Vm.AppendLocalListeningNote(CommentInputBox.Text);
        CommentInputBox.Text = string.Empty;
    }

    private async void OnStageSubtitleArtistClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm?.CurrentSong is not { } song) return;
        Vm.CloseNowPlaying();
        await Vm.OpenArtistFromSongAsync(song);
    }

    private async void OnQueueRowClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: SongItem song }) await Vm.JumpToQueueSongAsync(song);
    }

    private async void OnStageRemoveQueueItemClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (Vm is not null && sender is FrameworkElement { DataContext: SongItem song }) await Vm.RemoveFromPlayQueueAsync(song);
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
