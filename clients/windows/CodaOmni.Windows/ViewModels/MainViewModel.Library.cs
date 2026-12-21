// Windows 主视图模型资料库域：本地音频导入、聚合搜索、红心收藏、听歌报告、跨端快照与演示数据装配。

using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string _searchKeyword = string.Empty;

    public string SearchKeyword
    {
        get => _searchKeyword;
        set => SetField(ref _searchKeyword, value);
    }

    public ReportSummary Report => LocalLibraryService.BuildReport(History, 30);

    public void ImportFiles(IEnumerable<string> paths)
    {
        var imported = LocalLibraryService.ImportAudioFiles(paths);
        foreach (var item in imported) LocalTracks.Insert(0, item);
        NotifyHomeContentChanged();
        StatusMessage = imported.Count > 0 ? $"已导入 {imported.Count} 首本地音频" : "未识别到支持的音频文件";
    }

    public async Task SearchAsync()
    {
        var kw = SearchKeyword.Trim();
        if (string.IsNullOrEmpty(kw)) return;
        SearchResults.Clear();

        foreach (var local in LocalTracks.Where(s =>
                     s.Title.Contains(kw, StringComparison.OrdinalIgnoreCase) ||
                     s.ArtistText.Contains(kw, StringComparison.OrdinalIgnoreCase)))
        {
            SearchResults.Add(local);
        }

        if (BridgeOnline)
        {
            foreach (var r in await _bridge.AggregateSearchSongsAsync(kw)) SearchResults.Add(r);
        }
        StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首结果";
    }

    public void ToggleLikeCurrent()
    {
        if (CurrentSong is null) return;
        var existing = LikedSongs.FirstOrDefault(s => s.SongKey == CurrentSong.SongKey);
        if (existing is not null)
        {
            LikedSongs.Remove(existing);
            StatusMessage = $"已取消喜欢：{CurrentSong.Title}";
        }
        else
        {
            LikedSongs.Insert(0, CurrentSong);
            StatusMessage = $"已添加到我喜欢：{CurrentSong.Title}";
        }
        _library.SaveLikedSongs(LikedSongs);
    }

    public async Task PushSyncAsync()
    {
        var ok = await _bridge.PushSyncSnapshotAsync(LikedSongs);
        StatusMessage = ok ? $"已推送 {LikedSongs.Count} 首喜欢曲目到跨端快照" : "跨端同步推送失败";
    }

    public async Task PullSyncAsync()
    {
        var pulled = await _bridge.PullSyncLikedSongsAsync();
        var keys = LikedSongs.Select(s => s.SongKey).ToHashSet();
        var added = 0;
        foreach (var s in pulled.Where(s => keys.Add(s.SongKey)))
        {
            LikedSongs.Insert(0, s);
            added++;
        }
        if (added > 0) _library.SaveLikedSongs(LikedSongs);
        StatusMessage = $"已从跨端快照合并 {added} 首我喜欢的曲目";
    }

    public void ApplyDemoShowcase(
        IList<SongItem> tracks,
        List<LyricLineItem> lyrics,
        IList<CommentItem> comments,
        IList<PluginSummary> plugins)
    {
        LocalTracks.Clear();
        RecommendTracks.Clear();
        LikedSongs.Clear();
        Comments.Clear();
        Plugins.Clear();
        foreach (var song in tracks)
        {
            LocalTracks.Add(song);
            RecommendTracks.Add(song);
        }
        foreach (var fav in tracks.Take(3)) LikedSongs.Add(fav);
        foreach (var c in comments) Comments.Add(c);
        foreach (var p in plugins) Plugins.Add(p);

        BridgeOnline = true;
        CurrentSong = tracks.FirstOrDefault();
        DurationMs = CurrentSong?.DurationMs ?? 224_000;
        PositionMs = 22_500;
        IsPlaying = true;
        QualityLabel = "母带 · 24bit";
        History = tracks.Select((song, idx) => new ListeningRecordItem
        {
            SongKey = song.SongKey,
            Song = song,
            PlayedAt = DateTimeOffset.UtcNow.AddMinutes(-idx * 25).ToUnixTimeMilliseconds(),
            ListenedMs = 185_000 + idx * 14_000,
            Completed = true
        }).ToList();
        RefreshRecentRecords();
        OnPropertyChanged(nameof(FeaturedTracks));
        OnPropertyChanged(nameof(RecentAlbumTracks));
        OnPropertyChanged(nameof(Report));
        NotifyHomeContentChanged();
        ApplyParsedLyrics(lyrics);
        UpdateActiveLyric(PositionMs);
        StatusMessage = "演示模式 · Windows 原生 WPF + DWM Mica";
    }

    private void RefreshRecentRecords()
    {
        RecentRecords.Clear();
        foreach (var item in History.Take(30)) RecentRecords.Add(item);
    }
}
