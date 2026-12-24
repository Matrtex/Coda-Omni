// 按需同步已登录平台的喜欢曲目，按来源和歌曲标识合并本地收藏。

using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private bool _syncingLikedSongs;

    public string SyncLikedLabel => _syncingLikedSongs ? "正在同步…" : "同步喜欢";
    public bool CanSyncLiked => !_syncingLikedSongs;

    private int MergeLikedSongs(IEnumerable<SongItem> incoming)
    {
        var ordered = incoming.DistinctBy(song => song.SongKey).ToList();
        var existing = LikedSongs.Select(song => song.SongKey).ToHashSet();
        var added = ordered.Count(song => !existing.Contains(song.SongKey));
        if (added == 0) return 0;

        // 一次替换绑定集合，避免长列表逐首插到开头导致反序和反复布局。
        LikedSongs = new(ordered.Concat(LikedSongs).DistinctBy(song => song.SongKey));
        SyncTrackListPlayingStates(LikedSongs);
        if (!SuppressSettingsSave) _library.SaveLikedSongs(LikedSongs);
        OnPropertyChanged(nameof(LikedSongs));
        OnPropertyChanged(nameof(IsCurrentSongLiked));
        NotifyLibraryViewChanged();
        return added;
    }

    public async Task SyncLikedSongsAsync()
    {
        if (_syncingLikedSongs) return;
        var sources = PlatformAccounts.Where(p => p.Enabled && p.LoggedIn && p.HasLibrary
            && (SelectedPlatformId == "aggregate" || p.SourceId == SelectedPlatformId)).ToArray();
        if (sources.Length == 0)
        {
            ShowToast("请先连接支持同步收藏的音乐平台");
            return;
        }
        var version = _accountVersion;
        _syncingLikedSongs = true;
        OnPropertyChanged(nameof(SyncLikedLabel));
        OnPropertyChanged(nameof(CanSyncLiked));
        try
        {
            var results = await Task.WhenAll(sources.Select(source => LoadLikedSourceAsync(source.SourceId)));
            if (version != _accountVersion)
            {
                ShowToast("账号已刷新，请重新同步喜欢");
                return;
            }
            var failed = results.Count(rows => rows is null);
            var added = MergeLikedSongs(results.OfType<List<SongItem>>().SelectMany(rows => rows));
            ShowToast(failed == 0
                ? $"同步完成，新增 {added} 首喜欢的曲目"
                : $"已新增 {added} 首，{failed} 个平台同步失败，已保留原收藏");
        }
        finally
        {
            _syncingLikedSongs = false;
            OnPropertyChanged(nameof(SyncLikedLabel));
            OnPropertyChanged(nameof(CanSyncLiked));
        }
    }

    private async Task<List<SongItem>?> LoadLikedSourceAsync(string sourceId)
    {
        await _playlistSlots.WaitAsync();
        try
        {
            return await _bridge.Auth.FetchLibraryLikedSongsAsync(sourceId);
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            return null;
        }
        finally
        {
            _playlistSlots.Release();
        }
    }
}
