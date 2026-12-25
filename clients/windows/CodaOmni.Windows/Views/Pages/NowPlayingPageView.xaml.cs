// Windows 正在播放沉浸舞台后台逻辑：朦胧颗粒光幕自适应对比、右栏模式切换、评论与队列调度。

using System.Collections.Specialized;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class NowPlayingPageView : UserControl
{
    private static readonly Brush ActiveModeBgDark = CreateFrozenBrush(0x28, 0xFF, 0xFF, 0xFF);
    private static readonly Brush ActiveModeBgLight = CreateFrozenBrush(0x18, 0x3A, 0x3A, 0x3C);
    private static readonly Brush ActiveSortBgDark = CreateFrozenBrush(0x2C, 0xFF, 0xFF, 0xFF);
    private static readonly Brush ActiveSortBgLight = CreateFrozenBrush(0x1C, 0x3A, 0x3A, 0x3C);
    private static readonly Brush BrightScrimBrush = CreateFrozenScrim(
        Color.FromArgb(0xA4, 0xF4, 0xF6, 0xFB),
        Color.FromArgb(0xBA, 0xEB, 0xEE, 0xF7),
        Color.FromArgb(0xCE, 0xE4, 0xE8, 0xF4));
    private static readonly Brush DarkScrimBrush = CreateFrozenScrim(
        Color.FromArgb(0x3C, 0x11, 0x13, 0x1C),
        Color.FromArgb(0x56, 0x0F, 0x11, 0x1A),
        Color.FromArgb(0x7A, 0x0B, 0x0D, 0x14));
    private static readonly Brush BrightBorderBrush = CreateFrozenBrush(0x38, 0x3A, 0x3A, 0x3C);
    private static readonly Brush DarkBorderBrush = CreateFrozenBrush(0x48, 0xFF, 0xFF, 0xFF);

    private MainViewModel? _boundVm;
    private string _activeRightMode = "lyrics";

    private MainViewModel? Vm => DataContext as MainViewModel;

    public NowPlayingPageView()
    {
        InitializeComponent();
        AdaptiveContrast.ApplyToHost(StageRoot, isBrightBackdrop: false);
        InitializeLyricsScrollEngine();
        DataContextChanged += OnDataContextChanged;
        IsVisibleChanged += OnStageIsVisibleChanged;
        Unloaded += (_, _) =>
        {
            if (_boundVm is not null) _boundVm.IsContinuousLyricsStageActive = false;
            DisposeLyricsScrollEngine();
        };
    }

    private void SyncContinuousLyricsHostFlag()
    {
        if (_boundVm is not null)
        {
            _boundVm.IsContinuousLyricsStageActive = IsVisible && _activeRightMode == "lyrics";
        }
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

        SyncContinuousLyricsHostFlag();
        if (mode == "lyrics" && Vm is { ActiveLyricIndex: >= 0 })
        {
            ClearManualLyricsBrowse(recenter: false);
            RequestScrollToActiveLyric(instant: !animate);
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
            SyncContinuousLyricsHostFlag();
            QualityPicker.Close(instant: true);
            if (Vm is not null)
            {
                foreach (var line in Vm.LyricLines) line.ClearBlurEffect();
            }
            // 收起大屏时同步重置右栏回到默认歌词态，避免下次展开仍停留在上次打开的评论/队列页
            if (_activeRightMode != "lyrics") SelectRightPanelMode("lyrics", animate: false);
            return;
        }
        // 每次展开播放大屏均重置评论/队列面板，回归纯净同步歌词视图
        if (Vm is not null) _ = Vm.RefreshTrackQualitiesAsync();
        if (_activeRightMode != "lyrics") SelectRightPanelMode("lyrics", animate: false);
        SyncContinuousLyricsHostFlag();
        UpdateLoopModeVisuals();
        if (Vm is { ActiveLyricIndex: >= 0 })
        {
            ClearManualLyricsBrowse(recenter: false);
            RequestScrollToActiveLyric(instant: true);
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
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH > 1.0)
        {
            var padTop = Math.Round(Math.Max(160.0, viewportH * 0.38 - 34.0));
            var padBottom = Math.Round(Math.Max(220.0, viewportH * 0.62));
            if (Math.Abs(LyricsItemsControl.Padding.Top - padTop) > 2.0
                || Math.Abs(LyricsItemsControl.Padding.Bottom - padBottom) > 2.0)
            {
                LyricsItemsControl.Padding = new Thickness(10, padTop, 24, padBottom);
                if (IsVisible && _activeRightMode == "lyrics" && Vm is { ActiveLyricIndex: >= 0 } && !_isManualBrowsing)
                    ScheduleLyricsLayoutScroll(instant: true);
                return;
            }
        }
        if (IsVisible && _activeRightMode == "lyrics" && Vm is { ActiveLyricIndex: >= 0 } && !_isManualBrowsing)
        {
            RequestScrollToActiveLyric(instant: true);
        }
    }

    private void OnDataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_boundVm is not null)
        {
            _boundVm.IsContinuousLyricsStageActive = false;
            _boundVm.PropertyChanged -= OnVmPropertyChanged;
            _boundVm.ActiveLyricIndexChanged -= OnActiveLyricIndexChanged;
            _boundVm.TrackResetRequested -= OnTrackResetRequested;
            _boundVm.LyricLines.CollectionChanged -= OnLyricLinesChanged;
        }
        _boundVm = DataContext as MainViewModel;
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged += OnVmPropertyChanged;
            _boundVm.ActiveLyricIndexChanged += OnActiveLyricIndexChanged;
            _boundVm.TrackResetRequested += OnTrackResetRequested;
            _boundVm.LyricLines.CollectionChanged += OnLyricLinesChanged;
            SyncContinuousLyricsHostFlag();
            ApplyStageBokehBitmap(_boundVm.StageBokehBitmap, animate: false);
            ApplyStageContrastPolarity(_boundVm.IsStageBrightBackdrop);
            UpdateCommentSortVisuals();
            UpdateLoopModeVisuals();
        }
    }

    private void OnTrackResetRequested()
    {
        QualityPicker.Close(instant: true);
        void ResetForTrack()
        {
            CommentsScrollViewer?.ScrollToVerticalOffset(0);
            if (_activeRightMode == "comments" && IsVisible && Vm is not null)
                _ = Vm.LoadCommentsForCurrentSongAsync();
            ResetLyricsScrollForNewTrack();
        }
        if (Dispatcher.CheckAccess()) ResetForTrack();
        else Dispatcher.BeginInvoke(ResetForTrack);
    }

    private void OnLyricLinesChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        if (IsVisible && _activeRightMode == "lyrics" && _boundVm is { ActiveLyricIndex: >= 0 })
        {
            RequestScrollToActiveLyric(instant: true);
        }
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (_boundVm is null) return;
        if (e.PropertyName == nameof(MainViewModel.StageBokehBitmap))
        {
            Dispatcher.BeginInvoke(() => ApplyStageBokehBitmap(_boundVm.StageBokehBitmap, animate: IsVisible));
        }
        else if (e.PropertyName is nameof(MainViewModel.IsStageBrightBackdrop) or nameof(MainViewModel.StageBackdropLuminance))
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
            OnTrackResetRequested();
        }
        else if (e.PropertyName is nameof(MainViewModel.CurrentTrackQualities) or nameof(MainViewModel.CurrentAudioQualityId))
        {
            if (QualityPicker.IsOpen) SyncQualityPicker();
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

    /// 平滑双层交叉淡入大屏预模糊光幕，杜绝切歌空帧灰块与透明窗局部脏区撕裂。
    private void ApplyStageBokehBitmap(BitmapSource? nextBokeh, bool animate)
    {
        if (ReferenceEquals(StageBokehFront.Source, nextBokeh)) return;
        StageBokehFront.BeginAnimation(OpacityProperty, null);
        if (!animate || !IsVisible)
        {
            StageBokehBack.Source = nextBokeh;
            StageBokehFront.Source = nextBokeh;
            StageBokehFront.Opacity = nextBokeh is null ? 0.0 : 0.94;
            return;
        }
        StageBokehBack.Source = StageBokehFront.Source;
        StageBokehFront.Source = nextBokeh;
        StageBokehFront.Opacity = 0.0;
        if (nextBokeh is null)
        {
            StageBokehBack.Source = null;
            return;
        }
        var fade = new DoubleAnimation(0.0, 0.94, TimeSpan.FromMilliseconds(320))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };
        fade.Completed += (_, _) =>
        {
            if (ReferenceEquals(StageBokehFront.Source, nextBokeh))
            {
                StageBokehBack.Source = nextBokeh;
            }
        };
        StageBokehFront.BeginAnimation(OpacityProperty, fade);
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
            StageBackdropScrim.Background = BrightScrimBrush;
            ApplyChromeBrushes(palette.InkPrimary, palette.InkSecondary, palette.InkMuted, palette.Surface, BrightBorderBrush);
        }
        else
        {
            StageBackdropScrim.Background = DarkScrimBrush;
            ApplyChromeBrushes(palette.InkPrimary, palette.InkSecondary, palette.InkMuted, palette.SurfaceStrong, DarkBorderBrush);
        }
        SelectRightPanelMode(_activeRightMode, animate: false);
        UpdateCommentSortVisuals();
        UpdateLoopModeVisuals();
        ApplyContinuousLyricsFocus();
    }

    private void UpdateLoopModeVisuals()
    {
        if (Vm is null) return;
        var light = Vm.IsStageBrightBackdrop;
        var activeBg = light ? ActiveModeBgLight : ActiveModeBgDark;
        var activeStroke = light ? CreateFrozenBrush(0xDC, 0x3A, 0x3A, 0x3C) : CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
        var idleStroke = light ? CreateFrozenBrush(0x8E, 0x58, 0x58, 0x5E) : CreateFrozenBrush(0x96, 0xFF, 0xFF, 0xFF);

        BtnStageShuffle.Background = Vm.IsShuffleActive ? activeBg : Brushes.Transparent;
        StageShuffleIcon.Tint = Vm.IsShuffleActive ? activeStroke : idleStroke;

        BtnStageRepeat.Background = Vm.IsRepeatActive ? activeBg : Brushes.Transparent;
        StageRepeatIcon.Tint = Vm.IsRepeatActive ? activeStroke : idleStroke;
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
        StageQualityChevron.Tint = sub;
        CommentsBadgeBorder.Background = badgeBg;
        CommentsBadgeText.Foreground = ink;
        CommentsHeaderCount.Foreground = muted;
        StageGrabberPill.Background = grabberBg;
        StageCloseChevron.Tint = sub;
        StageSleepIcon.Tint = sub;
        StageShuffleIcon.Tint = sub;
        StageRepeatIcon.Tint = sub;
        StagePrevIcon.Tint = ink;
        StagePlayPauseIcon.Tint = ink;
        StageNextIcon.Tint = ink;
        StageVolLowIcon.Tint = muted;
        StageVolHighIcon.Tint = muted;
        StageCommentsIcon.Tint = sub;
        StageQueueIcon.Tint = sub;
        StageLyricsIcon.Tint = ink;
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
        var activeFg = light ? CreateFrozenBrush(0xDC, 0x3A, 0x3A, 0x3C) : CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
        var idleFg = light ? CreateFrozenBrush(0x9A, 0x58, 0x58, 0x5E) : CreateFrozenBrush(0xA6, 0xFF, 0xFF, 0xFF);

        BtnSortHot.Background = isHot ? activeBg : Brushes.Transparent;
        BtnSortHot.Foreground = isHot ? activeFg : idleFg;
        BtnSortHot.FontWeight = isHot ? FontWeights.SemiBold : FontWeights.Normal;

        BtnSortLatest.Background = isHot ? Brushes.Transparent : activeBg;
        BtnSortLatest.Foreground = isHot ? idleFg : activeFg;
        BtnSortLatest.FontWeight = isHot ? FontWeights.Normal : FontWeights.SemiBold;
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

    private static LinearGradientBrush CreateFrozenScrim(Color c0, Color c1, Color c2)
    {
        var brush = new LinearGradientBrush(
            new GradientStopCollection
            {
                new(c0, 0.0),
                new(c1, 0.51),
                new(c2, 1.0),
            },
            new Point(0, 0),
            new Point(1, 1));
        brush.Freeze();
        return brush;
    }
}
