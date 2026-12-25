// 分开管理本机红心、旧版待恢复收藏与本次已授权账号的云端收藏。

using System.Diagnostics;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly LocalLibraryService.LocalLikes _localLikes;
    private readonly List<SongItem> _legacyLikes;
    private readonly Dictionary<string, CloudLibrary> _cloudLibraries = new(StringComparer.OrdinalIgnoreCase);

    // 账号替换时整个对象作废，迟到的响应和旧取消令牌都无法写入新账号。
    private sealed class CloudLibrary(string sourceId, string? owner)
    {
        public string SourceId { get; } = sourceId;
        public string? Owner { get; } = owner;
        public List<SongItem>? Songs { get; set; }
        public int TotalCount { get; set; }
        public int NextOffset { get; set; }
        public bool HasMore { get; set; }
        public bool IsLoadingMore { get; set; }
        public Task<LibraryResult?>? Pending { get; set; }
        public CancellationTokenSource? Request { get; set; }
    }

    private sealed record LibraryResult(List<UserPlaylistItem> Playlists, int Count, int Added);

    public int TotalLikedCount
    {
        get
        {
            var activeCloud = _cloudLibraries.Values.ToList();
            var loadedCloudKeys = activeCloud
                .SelectMany(c => c.Songs ?? [])
                .Select(s => s.SongKey)
                .ToHashSet();
            var cloudTotal = activeCloud.Sum(c => Math.Max(c.TotalCount, c.Songs?.Count ?? 0));
            var extraLocal = _localLikes.Songs.Count(s => !loadedCloudKeys.Contains(s.SongKey));
            return Math.Max(LikedSongs.Count, cloudTotal + extraLocal);
        }
    }

    public string SyncLikedLabel => CanSyncLiked ? "同步喜欢" : "正在同步…";
    public bool CanSyncLiked => !_cloudLibraries.Values.Any(s => s.Pending is not null && SelectedSource(s.SourceId));
    public bool CanRestoreLegacyLikes => _legacyLikes.Any(song => SelectedSource(song.SourceId));

    private bool SelectedSource(string sourceId) => SelectedPlatformId == "aggregate"
        || string.Equals(SelectedPlatformId, sourceId, StringComparison.OrdinalIgnoreCase);

    private void NotifyLikedActions()
    {
        OnPropertyChanged(nameof(CanSyncLiked));
        OnPropertyChanged(nameof(SyncLikedLabel));
        OnPropertyChanged(nameof(CanRestoreLegacyLikes));
    }

    public int RestoreLegacyLikes()
    {
        var rows = _legacyLikes.Where(song => SelectedSource(song.SourceId)).ToList();
        if (rows.Count == 0) return 0;
        _localLikes.RestoredSources.AddRange(rows.Select(s => s.SourceId).Distinct(StringComparer.OrdinalIgnoreCase));
        _legacyLikes.RemoveAll(song => SelectedSource(song.SourceId));
        var added = MergeLikedSongs(rows);
        NotifyLikedActions();
        return added;
    }

    private void SaveLocalLikes()
    {
        if (!SuppressSettingsSave) _library.SaveLocalLikes(_localLikes);
    }

    // 只有用户主动导入的快照、恢复的旧版记录和手动红心可以持久化。
    private int MergeLikedSongs(IEnumerable<SongItem> incoming)
    {
        var existing = _localLikes.Songs.Select(s => s.SongKey).ToHashSet();
        var added = incoming.Where(s => existing.Add(s.SongKey)).ToList();
        _localLikes.Songs.InsertRange(0, added);
        SaveLocalLikes();
        RebuildLikedSongs();
        return added.Count;
    }

    private void RebuildLikedSongs()
    {
        var cloud = PlatformAccounts.Select(p => _cloudLibraries.GetValueOrDefault(p.SourceId))
            .OfType<CloudLibrary>().SelectMany(s => s.Songs ?? []);
        var rows = cloud.Concat(_localLikes.Songs).DistinctBy(song => song.SongKey).ToList();
        if (LikedSongs.SequenceEqual(rows))
        {
            NotifyLibraryPaginationState();
            return;
        }
        LikedSongs = new(rows);
        SyncTrackListPlayingStates(LikedSongs);
        if (ActivePlaylist is null) SyncDisplayedLibraryTracks(reset: false);
        OnPropertyChanged(nameof(LikedSongs));
        OnPropertyChanged(nameof(IsCurrentSongLiked));
        NotifyLibraryViewChanged();
    }

    public async Task SyncLikedSongsAsync()
    {
        if (!CanSyncLiked) return;
        var sources = _cloudLibraries.Values.Where(s => SelectedSource(s.SourceId)).ToArray();
        if (sources.Length == 0)
        {
            ShowToast("请先连接支持同步收藏的音乐平台");
            return;
        }
        var results = await Task.WhenAll(sources.Select(s => RefreshLikesAsync(s, forceRefresh: true)));
        if (sources.Any(s => !IsCurrentLibrary(s))) return;
        var failed = results.Count(r => r is null);
        var added = results.Sum(r => r?.Added ?? 0);
        ShowToast(failed == 0
            ? $"同步完成，新增 {added} 首喜欢的曲目"
            : $"已新增 {added} 首，{failed} 个平台同步失败，已保留原收藏");
    }

    public async Task SyncPlatformLibraryAsync(PlatformAccountItem platform)
    {
        if (!_cloudLibraries.TryGetValue(platform.SourceId, out var source)) return;
        var playlistsTask = RefreshPlaylistSourceAsync(platform.SourceId, CancellationToken.None);
        var likesTask = RefreshLikesAsync(source, forceRefresh: true);
        await Task.WhenAll(playlistsTask, likesTask);
        var result = await likesTask;
        if (!IsCurrentLibrary(source)) return;
        if (result is null)
        {
            StatusMessage = "同步资料库失败，已保留上次结果";
            return;
        }
        StatusMessage = $"已同步「{platform.Name}」，读取 {result.Count} 首喜欢，新增 {result.Added} 首";
    }

    private bool IsCurrentLibrary(CloudLibrary source) =>
        _cloudLibraries.GetValueOrDefault(source.SourceId) == source;

    private Task<LibraryResult?> RefreshLikesAsync(CloudLibrary source, bool forceRefresh = false)
    {
        if (source.Pending is { } pending) return pending;
        source.Request = new CancellationTokenSource();
        source.Pending = LoadLikedSourceAsync(source, source.Request.Token, forceRefresh);
        NotifyLikedActions();
        return source.Pending;
    }

    private async Task<LibraryResult?> LoadLikedSourceAsync(CloudLibrary source, CancellationToken token, bool forceRefresh)
    {
        // 首屏仅拉取第 1 页（50 首），避免千首级喜爱歌单阻塞客户端与后端。
        await Task.Yield();
        try
        {
            await _playlistSlots.WaitAsync(token);
            try
            {
                var page = await _bridge.Auth.FetchLikedSongsPageAsync(
                    source.SourceId, offset: 0, limit: ListInitialPageSize, refresh: forceRefresh, cancellationToken: token);
                if (token.IsCancellationRequested || !IsCurrentLibrary(source)) return null;
                var existing = LikedSongs.Select(s => s.SongKey).ToHashSet();
                source.Songs = page.Items.DistinctBy(s => s.SongKey).ToList();
                source.TotalCount = Math.Max(page.Total, source.Songs.Count);
                source.NextOffset = page.NextOffset;
                source.HasMore = page.HasMore;
                var added = source.Songs.Count(s => !existing.Contains(s.SongKey));
                RebuildLikedSongs();
                return new LibraryResult([], source.TotalCount, added);
            }
            finally
            {
                _playlistSlots.Release();
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return null; }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            Trace.TraceWarning("喜欢曲目刷新失败 {0} {1}", source.SourceId, ex.GetType().Name);
            return null;
        }
        finally
        {
            source.Pending = null;
            source.Request?.Dispose();
            source.Request = null;
            if (IsCurrentLibrary(source)) NotifyLikedActions();
        }
    }

    private async Task<List<SongItem>> LoadMoreCloudLikedSongsAsync(CancellationToken ct = default)
    {
        var source = _cloudLibraries.Values.FirstOrDefault(c =>
            SelectedSource(c.SourceId) && c.HasMore && !c.IsLoadingMore && c.Pending is null);
        if (source is null) return [];
        source.IsLoadingMore = true;
        try
        {
            var page = await _bridge.Auth.FetchLikedSongsPageAsync(
                source.SourceId, offset: source.NextOffset, limit: ListPageStep, cancellationToken: ct);
            if (ct.IsCancellationRequested || !IsCurrentLibrary(source)) return [];
            source.Songs ??= [];
            var existing = source.Songs.Select(s => s.SongKey).ToHashSet(StringComparer.OrdinalIgnoreCase);
            var added = page.Items.Where(s => existing.Add(s.SongKey)).ToList();
            source.Songs.AddRange(added);
            source.TotalCount = Math.Max(Math.Max(source.TotalCount, page.Total), source.Songs.Count);
            source.NextOffset = page.NextOffset;
            source.HasMore = page.HasMore && page.Items.Count > 0;
            RebuildLikedSongs();
            return added;
        }
        catch (OperationCanceledException) when (ct.IsCancellationRequested)
        {
            return [];
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            Trace.TraceWarning("增量加载喜欢曲目失败 {0} {1}", source.SourceId, ex.GetType().Name);
            return [];
        }
        finally
        {
            source.IsLoadingMore = false;
            if (IsCurrentLibrary(source)) NotifyLibraryPaginationState();
        }
    }
}
