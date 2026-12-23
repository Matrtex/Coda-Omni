// 切歌立即取消旧曲目的网络与文件读取，评论仅在面板可见时按需请求。

using System.IO;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private CancellationTokenSource? _trackRequest;
    private CancellationTokenSource? _commentRequest;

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
            QualityLabel = "无损 · 本地文件";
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
            // 音频流与歌词真并发拉取，切歌后零串行等待
            var lyricsTask = _bridge.Media.ResolveLyricsAsync(song, ct);
            var resolved = await _bridge.Media.ResolveAudioAsync(song, PreferredQuality, ct);
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
            if (resolved is null)
            {
                StatusMessage = $"未能解析音频流：{song.Title}";
                return;
            }
            QualityLabel = resolved.Value.QualityLabel;
            _audio.PlayUri(new Uri(resolved.Value.Url));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} · {QualityLabel}";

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
