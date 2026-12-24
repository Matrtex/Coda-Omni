// 切歌立即取消旧曲目的网络与文件读取，评论仅在面板可见时按需请求。

using System.IO;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private CancellationTokenSource? _trackRequest;
    private CancellationTokenSource? _commentRequest;
    private CancellationTokenSource? _qualityRequest;
    private CancellationTokenSource? _qualitySwitchCts;
    private readonly SemaphoreSlim _qualitySwitchLock = new(1, 1);
    private string? _currentAudioUrl;
    private bool _qualityQueryFailed;
    private IReadOnlyList<TrackQualityOptionItem> _playbackProfile = [];
    private string _currentAudioQualityId = string.Empty;
    private IReadOnlyList<TrackQualityOptionItem> _currentTrackQualities = [];

    public IReadOnlyList<TrackQualityOptionItem> CurrentTrackQualities
    {
        get => _currentTrackQualities;
        private set
        {
            if (!SetField(ref _currentTrackQualities, value)) return;
            OnPropertyChanged(nameof(HasQualityMenu));
            OnPropertyChanged(nameof(PreferredQualityLabel));
        }
    }

    public bool HasQualityMenu => CurrentTrackQualities.Count > 0;
    public string CurrentQualitySourceName { get; private set; } = string.Empty;
    public string CurrentAudioQualityId
    {
        get => _currentAudioQualityId;
        private set => SetField(ref _currentAudioQualityId, value);
    }

    private void ResetPlaybackQuality()
    {
        _qualitySwitchCts?.Cancel();
        _qualityRequest?.Cancel();
        _qualityRequest = null;
        _currentAudioUrl = null;
        CurrentQualitySourceName = string.Empty;
        _qualityQueryFailed = false;
        _playbackProfile = [];
        CurrentTrackQualities = [];
        CurrentAudioQualityId = string.Empty;
        QualityLabel = "音质未知";
    }

    // 查询目录独立于播放和歌词；重新进入舞台或展开菜单时可反映登录、插件更新后的档位。
    public async Task RefreshTrackQualitiesAsync()
    {
        var song = CurrentSong;
        if (song is null || !BridgeOnline || !string.IsNullOrWhiteSpace(song.LocalPath) || _qualityRequest != null) return;
        using var request = new CancellationTokenSource();
        _qualityRequest = request;
        try
        {
            var result = await _bridge.Media.QueryTrackQualitiesAsync(song, request.Token);
            if (request.IsCancellationRequested || !ReferenceEquals(CurrentSong, song)) return;
            _qualityQueryFailed = result is null;
            if (result is null)
            {
                if (CurrentTrackQualities.Count == 0) CurrentTrackQualities = _playbackProfile;
                return;
            }
            _playbackProfile = [];
            CurrentQualitySourceName = result.SourceName;
            CurrentTrackQualities = result.Qualities;
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        finally
        {
            if (_qualityRequest == request) _qualityRequest = null;
        }
    }

    private async Task LoadAndPlayAsync(SongItem song)
    {
        _trackRequest?.Cancel();
        _commentRequest?.Cancel();
        using var request = new CancellationTokenSource();
        _trackRequest = request;
        try
        {
            await LoadSongAsync(song, ++_loadGeneration, request.Token);
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (_trackRequest == request) StatusMessage = $"加载曲目失败：{ex.Message}";
        }
        finally
        {
            if (_trackRequest == request) _trackRequest = null;
        }
    }

    private async Task LoadSongAsync(SongItem song, long gen, CancellationToken ct)
    {
        FlushListeningRecord(false);
        _audio.StopForTrackSwitch();
        ResetPlaybackQuality();
        CurrentSong = song;
        PositionMs = 0;
        DurationMs = song.DurationMs;
        _lyrics.Clear();
        LyricLines.Clear();
        ActiveLyricIndex = -1;
        OnPropertyChanged(nameof(HasSyncedLyricsVisibility));
        OnPropertyChanged(nameof(EmptyLyricsVisibility));
        Comments.Clear();
        CommentTotalCount = 0;
        CurrentLyricLineProgress = 0;
        CurrentLyricLine = "正在加载歌词...";
        CurrentLyricTranslation = string.Empty;
        _ = UpdateStageLuminanceAsync(song.CoverUrl, gen);

        if (!string.IsNullOrWhiteSpace(song.LocalPath) && File.Exists(song.LocalPath))
        {
            _currentAudioUrl = song.LocalPath;
            QualityLabel = "本地原文件";
            _audio.PlayUri(new Uri(song.LocalPath));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} - {song.ArtistText}";

            if (!string.IsNullOrWhiteSpace(song.LocalLrcPath) && File.Exists(song.LocalLrcPath))
            {
                var lrcText = await File.ReadAllTextAsync(song.LocalLrcPath, ct);
                if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
                ApplyParsedLyrics(LyricParser.ParseLrc(lrcText));
                return;
            }
        }
        else if (BridgeOnline)
        {
            // 音频流、平台单曲音质目录与歌词真并发拉取，切歌后零串行等待
            var lyricsTask = _bridge.Media.ResolveLyricsAsync(song, ct);
            _ = RefreshTrackQualitiesAsync();
            var outcome = await _bridge.Media.ResolveAudioDetailedAsync(song, PreferredQuality, allowQualityDowngrade: true, ct);
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;

            // 仅在单曲查询失败后使用解析响应的静态声明，避免两次响应到达顺序改变可选档位。
            if (string.IsNullOrEmpty(CurrentQualitySourceName)) CurrentQualitySourceName = outcome.SourceName;
            if (_qualityRequest is not null || _qualityQueryFailed)
            {
                _playbackProfile = outcome.AvailableQualities;
                if (_qualityQueryFailed) CurrentTrackQualities = _playbackProfile;
            }

            if (!outcome.IsPlayable)
            {
                _currentAudioUrl = null;
                QualityLabel = "暂不可播";
                var reasonText = string.IsNullOrWhiteSpace(outcome.Message) ? $"当前平台暂无法播放：{song.Title}" : outcome.Message;
                StatusMessage = reasonText;
                ShowToast(reasonText);
                CurrentLyricLine = reasonText;
                return;
            }

            _currentAudioUrl = outcome.Url;
            CurrentAudioQualityId = outcome.QualityId;
            QualityLabel = outcome.QualityLabel;
            _audio.PlayUri(new Uri(outcome.Url!));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = outcome.IsTrial && !string.IsNullOrWhiteSpace(outcome.Message)
                ? outcome.Message
                : $"正在播放：{song.Title} · {QualityLabel}";
            if (outcome.IsTrial && !string.IsNullOrWhiteSpace(outcome.Message))
            {
                ShowToast(outcome.Message);
            }

            var (lrc, trans, roman) = await lyricsTask;
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
            if (!string.IsNullOrWhiteSpace(lrc))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(lrc, trans, filterMetadata: true, roman));
            }
            else
            {
                CurrentLyricLine = "暂无同步歌词";
            }
            return;
        }

        if (BridgeOnline)
        {
            var (lrc, trans, roman) = await _bridge.Media.ResolveLyricsAsync(song, ct);
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
            if (!string.IsNullOrWhiteSpace(lrc))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(lrc, trans, filterMetadata: true, roman));
            }
            else
            {
                CurrentLyricLine = "暂无同步歌词";
            }
            return;
        }
        CurrentLyricLine = "暂无同步歌词";
    }

    public async Task SwitchCommentSortAsync(string sort)
    {
        var normalized = string.Equals(sort, "latest", StringComparison.OrdinalIgnoreCase) ? "latest" : "hot";
        if (CommentSort == normalized && Comments.Count > 0) return;
        CommentSort = normalized;
        await LoadCommentsForCurrentSongAsync(normalized);
    }

    public async Task LoadCommentsForCurrentSongAsync(string? sort = null)
    {
        var song = CurrentSong;
        if (song is null || !BridgeOnline)
        {
            Comments.Clear();
            OnPropertyChanged(nameof(CommentsEmptyVisibility));
            return;
        }
        var targetSort = string.IsNullOrWhiteSpace(sort) ? CommentSort : sort;
        _commentRequest?.Cancel();
        using var request = new CancellationTokenSource();
        _commentRequest = request;
        IsLoadingComments = true;
        try
        {
            var (fetched, total) = await _bridge.Media.FetchCommentsWithTotalAsync(song, targetSort, request.Token);
            if (request.IsCancellationRequested || !ReferenceEquals(CurrentSong, song)) return;
            Comments.Clear();
            foreach (var c in fetched) Comments.Add(c);
            CommentTotalCount = total;
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (_commentRequest == request) StatusMessage = $"未能加载评论：{ex.Message}";
        }
        finally
        {
            if (_commentRequest == request)
            {
                _commentRequest = null;
                IsLoadingComments = false;
                OnPropertyChanged(nameof(CommentsEmptyVisibility));
            }
        }
    }

}
