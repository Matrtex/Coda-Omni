// Windows 主视图模型播放列表、轻提示、音质切换、评论总数与卡片播放律动状态域。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string? _playingPlaylistKey;
    private long _commentTotalCount;
    private double _currentLyricLineProgress;
    private long _loadGeneration;

    public bool IsManualLyricBrowsing => _manualLyricFocusIndex.HasValue;

    public event Action<string>? ToastRequested;

    public void ShowToast(string message)
    {
        if (string.IsNullOrWhiteSpace(message)) return;
        StatusMessage = message;
        ToastRequested?.Invoke(message);
    }

    public void NotifyEmptyTrackInteraction() =>
        ShowToast("当前暂无正在播放的音乐，请先在主页或搜索中选择歌曲");

    public string PlayQueueCountLabel => PlayQueue.Count > 0 ? $"共 {PlayQueue.Count} 首" : "暂无曲目";

    public Visibility IsPlayQueueEmptyVisibility =>
        PlayQueue.Count == 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasPlayQueueVisibility =>
        PlayQueue.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public long CommentTotalCount
    {
        get => _commentTotalCount;
        private set
        {
            if (SetField(ref _commentTotalCount, Math.Max(0, value)))
            {
                OnPropertyChanged(nameof(CommentBadgeLabel));
                OnPropertyChanged(nameof(HasCommentBadgeVisibility));
                OnPropertyChanged(nameof(CommentsHeaderCountText));
            }
        }
    }

    public string CommentBadgeLabel => FormatCommentCountCompact(_commentTotalCount);

    public string CommentsHeaderCountText => _commentTotalCount > 0
        ? FormatCommentCountCompact(_commentTotalCount)
        : string.Empty;

    public Visibility HasCommentBadgeVisibility =>
        _commentTotalCount > 0 ? Visibility.Visible : Visibility.Collapsed;

    public double CurrentLyricLineProgress
    {
        get => _currentLyricLineProgress;
        private set => SetField(ref _currentLyricLineProgress, Math.Clamp(value, 0.0, 1.0));
    }

    public static string FormatCommentCountCompact(long total)
    {
        if (total <= 0) return string.Empty;
        if (total >= 100_000) return "10万+";
        if (total >= 10_000) return $"{total / 10_000.0:0.#}万";
        if (total > 999) return "999+";
        return total.ToString();
    }

    private void NotifyQueueStateChanged()
    {
        OnPropertyChanged(nameof(PlayQueueCountLabel));
        OnPropertyChanged(nameof(IsPlayQueueEmptyVisibility));
        OnPropertyChanged(nameof(HasPlayQueueVisibility));
    }

    /// 同步任意曲目集合的「当前曲目」与「正在播放律动声波」实时状态（供 Cover Flow 翻转列表、队列与详情页复用）。
    public void SyncTrackListPlayingStates(IEnumerable<SongItem>? tracks)
    {
        if (tracks is null) return;
        var currentKey = CurrentSong?.SongKey;
        var playingKey = IsPlaying ? currentKey : null;
        foreach (var s in tracks)
        {
            s.IsCurrentTrack = currentKey is not null && s.SongKey == currentKey;
            s.IsNowPlaying = playingKey is not null && s.SongKey == playingKey;
        }
    }

    /// 同步主页、队列、搜索、歌手/专辑详情与 Cover Flow 歌单曲目的实时律动声波状态。
    public void RefreshCardPlayingStates()
    {
        var activePl = IsPlaying ? _playingPlaylistKey : null;
        SyncTrackListPlayingStates(RecommendTracks);
        SyncTrackListPlayingStates(LocalTracks);
        SyncTrackListPlayingStates(PlayQueue);
        SyncTrackListPlayingStates(ActivePlaylistTracks);
        SyncTrackListPlayingStates(LikedSongs);
        SyncTrackListPlayingStates(SearchResults);
        SyncTrackListPlayingStates(SearchDisplayedSongs);
        SyncTrackListPlayingStates(ArtistHotSongs);
        SyncTrackListPlayingStates(AlbumTracks);
        SyncTrackListPlayingStates(CollectionTracks);
        foreach (var pl in RecommendPlaylists)
        {
            pl.IsNowPlaying = activePl is not null && pl.PlaylistKey == activePl;
            if (pl.Songs.Count > 0) SyncTrackListPlayingStates(pl.Songs);
        }
        foreach (var pl in UserPlaylists)
        {
            pl.IsNowPlaying = activePl is not null && pl.PlaylistKey == activePl;
            if (pl.Songs.Count > 0) SyncTrackListPlayingStates(pl.Songs);
        }
    }

    /// 点击精选大卡播控按钮：若正是当前曲目直接切换播放/暂停，否则立即起播。
    public async Task ToggleOrPlaySongAsync(SongItem song, IList<SongItem> pool)
    {
        if (CurrentSong?.SongKey == song.SongKey)
        {
            TogglePlayPause();
            return;
        }
        _playingPlaylistKey = null;
        var list = pool.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        if (idx < 0)
        {
            list.Insert(0, song);
            idx = 0;
        }
        await PlaySongsAsync(list, idx);
    }

    /// 点击歌单封面右下角液态玻璃播放按钮：免跳转直接起播该歌单并点亮三柱律动声波。
    public async Task PlayPlaylistDirectAsync(UserPlaylistItem playlist)
    {
        if (_playingPlaylistKey == playlist.PlaylistKey && CurrentSong is not null)
        {
            TogglePlayPause();
            return;
        }

        var tracks = playlist.Songs;
        if ((tracks is null || tracks.Count == 0) && playlist.IsCloud && BridgeOnline)
        {
            ShowToast($"正在加载歌单「{playlist.Name}」…");
            tracks = await _bridge.Auth.FetchPlaylistTracksAsync(playlist.SourceId, playlist.Id);
            playlist.Songs = tracks;
        }

        if (tracks is null || tracks.Count == 0)
        {
            ShowToast($"歌单「{playlist.Name}」暂无可播曲目");
            return;
        }

        _playingPlaylistKey = playlist.PlaylistKey;
        await PlaySongsAsync(tracks, 0);
        RefreshCardPlayingStates();
    }

    /// 正在播放页点击音质胶囊弹性切换音质：单通道取消 + 防抖 + 串行锁 + 同 URL 短路，杜绝高频切换导致闪退或资源泄漏。
    public async Task SwitchPlaybackQualityAsync(string quality)
    {
        var normalized = string.IsNullOrWhiteSpace(quality) ? "lossless" : quality.Trim().ToLowerInvariant();
        var song = CurrentSong;
        if (song is null)
        {
            PreferredQuality = normalized;
            ShowToast($"已将默认音质设为 {FormatHelpers.FormatQualityLabel(normalized)}");
            return;
        }
        if (!string.IsNullOrWhiteSpace(song.LocalPath))
        {
            ShowToast("本地无损音频将始终按原文件播放");
            return;
        }
        if (!BridgeOnline)
        {
            ShowToast("离线模式下无法切换在线音质");
            return;
        }

        // 校验当前平台/曲目是否确实提供目标音质，拒绝向不支持档位反复发起重连
        if (_currentTrackQualities.Count > 0)
        {
            var targetOpt = _currentTrackQualities.FirstOrDefault(q => string.Equals(q.Id, normalized, StringComparison.OrdinalIgnoreCase));
            if (targetOpt is null)
            {
                ShowToast($"{_currentQualitySourceName} 暂不支持 {FormatHelpers.FormatQualityLabel(normalized)}");
                return;
            }
            if (!targetOpt.Available || !targetOpt.Selectable)
            {
                ShowToast(string.IsNullOrWhiteSpace(targetOpt.Reason) ? $"当前平台仅提供 {targetOpt.Label}" : targetOpt.Reason);
                return;
            }
        }

        if (string.Equals(_currentAudioQualityId, normalized, StringComparison.OrdinalIgnoreCase) && !string.IsNullOrWhiteSpace(_currentAudioUrl))
        {
            ShowToast($"当前已是 {QualityLabel}");
            return;
        }

        _qualitySwitchCts?.Cancel();
        var switchCts = new CancellationTokenSource();
        _qualitySwitchCts = switchCts;
        var ct = switchCts.Token;
        var gen = ++_loadGeneration;
        var acquired = false;
        try
        {
            // 160ms 合并防抖，快速连点只执行最后一次切换，避免音频会话与解码线程风暴
            await Task.Delay(160, ct);
            await _qualitySwitchLock.WaitAsync(ct);
            acquired = true;
            if (ct.IsCancellationRequested || gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;

            var resumeMs = PositionMs;
            var wasPlaying = IsPlaying;
            var outcome = await _bridge.Media.ResolveAudioDetailedAsync(song, normalized, allowQualityDowngrade: false, ct);
            if (ct.IsCancellationRequested || gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;

            if (!outcome.IsPlayable)
            {
                ShowToast(string.IsNullOrWhiteSpace(outcome.Message)
                    ? $"当前曲目暂不支持 {FormatHelpers.FormatQualityLabel(normalized)}"
                    : outcome.Message);
                return;
            }

            PreferredQuality = normalized;
            _currentAudioQualityId = outcome.QualityId;
            QualityLabel = outcome.QualityLabel;

            // 若新档位与当前流地址一致（例如平台实际返回同一文件），直接更新标识不重建播放器
            if (string.Equals(outcome.Url, _currentAudioUrl, StringComparison.OrdinalIgnoreCase))
            {
                ShowToast($"当前音质：{QualityLabel}");
                return;
            }

            _currentAudioUrl = outcome.Url;
            _audio.PlayUri(new Uri(outcome.Url!));
            if (resumeMs > 500)
            {
                _audio.SeekToMs(resumeMs);
                PositionMs = resumeMs;
            }
            if (!wasPlaying)
            {
                _audio.TogglePlayPause();
            }
            ShowToast($"已切换音质：{QualityLabel}");
        }
        catch (OperationCanceledException) when (ct.IsCancellationRequested)
        {
            // 已被更新的音质切换或切歌请求取代
        }
        catch (Exception ex)
        {
            ShowToast($"切换音质失败：{ex.Message}");
        }
        finally
        {
            if (acquired) _qualitySwitchLock.Release();
            if (ReferenceEquals(_qualitySwitchCts, switchCts)) _qualitySwitchCts = null;
            switchCts.Dispose();
        }
    }

    public void AddToPlayQueue(SongItem song)
    {
        var idx = _audio.Enqueue(song);
        SyncPlayQueueCollection();
        ShowToast(idx >= 0 ? $"已加入播放列表：{song.Title}" : $"已在播放列表中：{song.Title}");
    }

    public void PlayNextInQueue(SongItem song)
    {
        _audio.InsertNext(song);
        SyncPlayQueueCollection();
        ShowToast($"已设为下一首播放：{song.Title}");
    }

    public async Task JumpToQueueSongAsync(SongItem song)
    {
        var idx = PlayQueue.ToList().FindIndex(s => s.SongKey == song.SongKey);
        if (idx < 0) return;
        _audio.SetQueue(PlayQueue.ToList(), idx);
        if (_audio.CurrentSong is not null) await LoadAndPlayAsync(_audio.CurrentSong);
    }

    public async Task RemoveFromPlayQueueAsync(SongItem song)
    {
        var idx = PlayQueue.ToList().FindIndex(s => s.SongKey == song.SongKey);
        if (idx < 0) return;
        if (!_audio.RemoveAt(idx, out var removedCurrent)) return;
        SyncPlayQueueCollection();
        if (PlayQueue.Count == 0)
        {
            ResetCurrentTrackState();
            ShowToast("播放列表已清空");
            return;
        }
        if (removedCurrent && _audio.CurrentSong is not null)
        {
            await LoadAndPlayAsync(_audio.CurrentSong);
        }
    }

    public void ClearPlayQueue()
    {
        if (PlayQueue.Count == 0)
        {
            ShowToast("播放列表当前为空");
            return;
        }
        _audio.ClearQueue();
        SyncPlayQueueCollection();
        ResetCurrentTrackState();
        ShowToast("已清空播放列表");
    }

    public void CycleSleepTimer()
    {
        var presets = new[] { 0, 15, 30, 60 };
        var idx = Array.IndexOf(presets, SleepMinutesLeft);
        var next = presets[(idx + 1) % presets.Length];
        SleepMinutesLeft = next;
        _sleepTimer.Stop();
        if (next > 0)
        {
            _sleepTimer.Start();
            StatusMessage = $"已开启睡眠定时：{next} 分钟后暂停";
        }
        else
        {
            StatusMessage = "已关闭睡眠定时";
        }
    }

    public void AppendLocalListeningNote(string rawText)
    {
        var text = rawText.Trim();
        if (string.IsNullOrEmpty(text)) return;
        var now = DateTime.Now;
        Comments.Insert(0, new CommentItem
        {
            Id = $"local-{DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()}",
            Nickname = "我的听歌笔记",
            TimeLabel = $"{now.Year}年{now.Month}月{now.Day}日 · 仅本机可见",
            Content = text,
            LikedCount = 1,
        });
        OnPropertyChanged(nameof(CommentsEmptyVisibility));
        StatusMessage = "已保存本机听歌笔记";
    }

    public bool IsMuted => _volume <= 0.001;

    public string VolumeIconKey => _volume switch
    {
        <= 0.001 => "volumeMute",
        <= 0.50 => "volumeLow",
        _ => "volumeHigh"
    };

    public string VolumePercentLabel => IsMuted ? "静音" : $"{Math.Round(_volume * 100.0):0}%";

    private void NotifyVolumeVisualsChanged()
    {
        OnPropertyChanged(nameof(IsMuted));
        OnPropertyChanged(nameof(VolumeIconKey));
        OnPropertyChanged(nameof(VolumePercentLabel));
    }

    /// 点击扬声器图标一键静音 / 恢复上次音量。
    public void ToggleMute()
    {
        if (IsMuted)
        {
            Volume = _volumeBeforeMute > 0.05 ? _volumeBeforeMute : 0.5;
        }
        else
        {
            _volumeBeforeMute = _volume > 0.05 ? _volume : 0.5;
            Volume = 0.0;
        }
    }

    /// 鼠标悬停音量区域滚动微调音量（每次滚轮步进 5%）。
    public void AdjustVolumeByDelta(double delta)
    {
        Volume = Math.Clamp(Math.Round((Volume + delta) * 100.0) / 100.0, 0.0, 1.0);
    }

    private void SyncPlayQueueCollection()
    {
        PlayQueue.Clear();
        foreach (var item in _audio.Queue) PlayQueue.Add(item);
        SyncTrackListPlayingStates(PlayQueue);
        NotifyQueueStateChanged();
    }

    private void ResetCurrentTrackState()
    {
        _trackRequest?.Cancel();
        _commentRequest?.Cancel();
        _loadGeneration++;
        _playingPlaylistKey = null;
        CurrentSong = null;
        PositionMs = 0;
        DurationMs = 0;
        CurrentLyricLineProgress = 0;
        LyricLines.Clear();
        ActiveLyricIndex = -1;
        OnPropertyChanged(nameof(HasSyncedLyricsVisibility));
        OnPropertyChanged(nameof(EmptyLyricsVisibility));
        CurrentLyricLine = "暂无同步歌词";
        CurrentLyricTranslation = string.Empty;
        Comments.Clear();
        CommentTotalCount = 0;
        OnPropertyChanged(nameof(CommentsEmptyVisibility));
        RefreshCardPlayingStates();
    }
}
