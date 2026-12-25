// 切歌优先解析音频，稳定后再加载歌词和当前面板需要的音质、评论。

using System.IO;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private CancellationTokenSource? _trackRequest;
    private CancellationTokenSource? _metadataRequest;
    private Task<bool> _metadataReady = Task.FromResult(true);
    private CancellationTokenSource? _commentRequest;
    private CancellationTokenSource? _qualityRequest;
    private Task _qualityRefresh = Task.CompletedTask;
    private CancellationTokenSource? _qualitySwitchCts;
    private readonly SemaphoreSlim _qualitySwitchLock = new(1, 1);
    /// 即使重复点击同一曲目引用，也通知歌词舞台重置滚动与手动浏览焦点。
    public event Action? TrackResetRequested;
    private string? _currentAudioUrl;
    private (int Plugins, int Accounts, string Bridge) _qualityContext;
    private long _qualityRefreshAfter;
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
        _qualityRefresh = Task.CompletedTask;
        _currentAudioUrl = null;
        CurrentQualitySourceName = string.Empty;
        _qualityRefreshAfter = 0;
        _playbackProfile = [];
        CurrentTrackQualities = [];
        CurrentAudioQualityId = string.Empty;
        QualityLabel = "音质未知";
    }

    // 仅复用当前歌曲最近一次成功的目录，刷新账号、插件或更换桥接后立即失效。
    public async Task RefreshTrackQualitiesAsync()
    {
        var song = CurrentSong;
        var gen = _loadGeneration;
        if (song is null || !string.IsNullOrWhiteSpace(song.LocalPath) || !await _metadataReady ||
            !BridgeOnline || gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
        var context = (_pluginVersion, _accountVersion, BridgeUrl);
        if (_qualityContext == context && (!_qualityRefresh.IsCompleted || Environment.TickCount64 < _qualityRefreshAfter))
        {
            await _qualityRefresh;
            return;
        }
        _qualityRequest?.Cancel();
        _qualityContext = context;
        _qualityRefreshAfter = 0;
        _qualityRefresh = QueryTrackQualitiesAsync(song, gen, context);
        await _qualityRefresh;
    }

    private async Task QueryTrackQualitiesAsync(SongItem song, long gen, (int, int, string) context)
    {
        using var request = new CancellationTokenSource();
        _qualityRequest = request;
        try
        {
            var result = await _bridge.Media.QueryTrackQualitiesAsync(song, request.Token);
            if (request.IsCancellationRequested || gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)
                || context != (_pluginVersion, _accountVersion, BridgeUrl)) return;
            if (result is null)
            {
                if (CurrentTrackQualities.Count == 0) CurrentTrackQualities = _playbackProfile;
                return;
            }
            _qualityRefreshAfter = Environment.TickCount64 + 30_000;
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
        var gen = ++_loadGeneration;
        var superseding = _trackRequest is not null;
        _trackRequest?.Cancel();
        _metadataRequest?.Cancel();
        _commentRequest?.Cancel();
        using var request = new CancellationTokenSource();
        _trackRequest = request;
        var ready = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        _metadataReady = ready.Task;
        var handedOff = false;
        try
        {
            await LoadSongAsync(song, gen, superseding, request.Token);
            if (request.IsCancellationRequested || gen != _loadGeneration) return;
            _ = LoadMetadataAsync(song, gen, ready);
            handedOff = true;
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!request.IsCancellationRequested && gen == _loadGeneration) StatusMessage = $"加载曲目失败：{ex.Message}";
        }
        finally
        {
            if (!handedOff) ready.TrySetResult(false);
            if (_trackRequest == request) _trackRequest = null;
        }
    }

    private async Task LoadSongAsync(SongItem song, long gen, bool superseding, CancellationToken ct)
    {
        FlushListeningRecord(false);
        _audio.StopForTrackSwitch();
        ResetPlaybackQuality();
        var sameSongRef = ReferenceEquals(CurrentSong, song);
        CurrentSong = song;
        if (sameSongRef) TrackResetRequested?.Invoke();
        PositionMs = 0;
        DurationMs = song.DurationMs;
        _lyrics.Clear();
        LyricLines.Clear();
        _manualLyricFocusIndex = null;
        OnPropertyChanged(nameof(IsManualLyricBrowsing));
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
            _playUri(new Uri(song.LocalPath));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} - {song.ArtistText}";
        }
        else if (BridgeOnline)
        {
            // 只合并上次解析尚未结束时的连点，正常点歌直接发起请求。
            if (superseding) await Task.Delay(90, ct);
            ct.ThrowIfCancellationRequested();
            var outcome = await _bridge.Media.ResolveAudioDetailedAsync(song, PreferredQuality, allowQualityDowngrade: true, ct);
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;

            CurrentQualitySourceName = outcome.SourceName;
            _playbackProfile = outcome.AvailableQualities;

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
            _playUri(new Uri(outcome.Url!));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = outcome.IsTrial && !string.IsNullOrWhiteSpace(outcome.Message)
                ? outcome.Message
                : $"正在播放：{song.Title} · {QualityLabel}";
            if (outcome.IsTrial && !string.IsNullOrWhiteSpace(outcome.Message))
            {
                ShowToast(outcome.Message);
            }
        }
        else CurrentLyricLine = "暂无同步歌词";
    }

    // 同一插件可能串行执行请求。短暂等待切歌稳定后再放行辅助查询，播放调用方无需等待歌词。
    private async Task LoadMetadataAsync(SongItem song, long gen, TaskCompletionSource<bool> ready)
    {
        using var request = new CancellationTokenSource();
        _metadataRequest = request;
        var ct = request.Token;
        bool Current() => !ct.IsCancellationRequested && gen == _loadGeneration && ReferenceEquals(CurrentSong, song);
        try
        {
            var localLyrics = !string.IsNullOrWhiteSpace(song.LocalPath) && File.Exists(song.LocalLrcPath);
            if (!localLyrics && BridgeOnline) await Task.Delay(180, ct);
            if (!Current()) return;
            var lyrics = !localLyrics && BridgeOnline && _currentAudioUrl is not null
                ? _bridge.Media.ResolveLyricsAsync(song, ct)
                : null;
            ready.TrySetResult(true);
            if (ActivePage == "lyrics") _ = RefreshTrackQualitiesAsync();
            if (_currentAudioUrl is null) return;

            string? lrc = null, trans = null, roman = null;
            if (localLyrics) lrc = await File.ReadAllTextAsync(song.LocalLrcPath!, ct);
            else if (lyrics is not null) (lrc, trans, roman) = await lyrics;
            if (!Current()) return;
            if (string.IsNullOrWhiteSpace(lrc))
            {
                CurrentLyricLine = "暂无同步歌词";
                return;
            }
            var parsed = await Task.Run(() => LyricParser.ParseLrc(lrc, trans, filterMetadata: false, roman), ct);
            if (Current()) ApplyParsedLyrics(parsed);
        }
        catch (OperationCanceledException) when (ct.IsCancellationRequested) { }
        catch (Exception)
        {
            if (Current()) CurrentLyricLine = "歌词加载失败";
        }
        finally
        {
            ready.TrySetResult(false);
            if (_metadataRequest == request) _metadataRequest = null;
        }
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
            if (!await _metadataReady || request.IsCancellationRequested || !ReferenceEquals(CurrentSong, song)) return;
            var (fetched, total) = await _bridge.Media.FetchCommentsWithTotalAsync(song, targetSort, request.Token);
            if (request.IsCancellationRequested || !ReferenceEquals(CurrentSong, song)) return;
            Comments.Clear();
            foreach (var c in fetched) Comments.Add(c);
            CommentTotalCount = total;
        }
        catch (OperationCanceledException) when (request.IsCancellationRequested) { }
        catch (Exception ex)
        {
            if (!request.IsCancellationRequested && _commentRequest == request) StatusMessage = $"未能加载评论：{ex.Message}";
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
