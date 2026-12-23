// 推荐按平台渐进上屏，刷新期间保留旧内容并丢弃已切换平台的迟到结果。

using System.Collections.ObjectModel;
using System.IO;
using System.Net.Http;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private CancellationTokenSource? _recommendRequest;
    private string? _displayedSource;

    public async Task RefreshRecommendAsync()
    {
        const string refreshError = "暂时无法刷新推荐，请稍后重试";
        _recommendRequest?.Cancel();
        using var request = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        _recommendRequest = request;
        var selected = SelectedPlatformId;
        var aggregate = selected == "aggregate";
        IsLoadingHome = true;
        var tracks = new List<SongItem>();
        var playlists = new List<UserPlaylistItem>();
        var albums = new List<AlbumItem>();
        var pending = new List<RecommendationShelf>();
        var previous = aggregate && _displayedSource == selected
            ? new RecommendationShelf([.. RecommendTracks], [.. RecommendPlaylists], [.. RecommendAlbums])
            : null;
        var succeeded = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var failed = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var received = false;
        var completed = false;
        bool Current() => _recommendRequest == request && SelectedPlatformId == selected;

        void Publish(bool final = false)
        {
            SyncTrackListPlayingStates(tracks);
            foreach (var list in playlists) list.IsNowPlaying = IsPlaying && list.PlaylistKey == _playingPlaylistKey;
            // 同一聚合页先保留未返回的平台，结束时仅保留失败平台的旧卡片。
            bool Keep(string id) => !succeeded.Contains(id) && (!final || !completed || failed.Contains(id));
            ReconcileRows(RecommendTracks, previous is null ? tracks :
                tracks.Concat(previous.Tracks.Where(s => Keep(s.SourceId))).ToList());
            ReconcileRows(RecommendPlaylists, previous is null ? playlists :
                playlists.Concat(previous.Playlists.Where(s => Keep(s.SourceId))).ToList());
            ReconcileRows(RecommendAlbums, previous is null ? albums :
                albums.Concat(previous.Albums.Where(s => Keep(s.SourceId))).ToList());
            _displayedSource = selected;
            IsLoadingHome = false;
            RefreshSearchCategoryCovers();
            NotifyHomeContentChanged();
        }

        try
        {
            await foreach (var shelf in _bridge.Media.StreamRecommendationsAsync(aggregate ? null : selected, request.Token))
            {
                if (!Current()) return;
                if (shelf.Failed)
                {
                    failed.Add(shelf.SourceId ?? selected);
                    continue;
                }
                if (shelf.SourceId is { Length: > 0 } id) succeeded.Add(id);
                else previous = null;
                if (shelf.Tracks.Count + shelf.Albums.Count + shelf.Playlists.Count == 0) continue;
                received = true;
                if (aggregate)
                {
                    // 先为每个平台展示前几项，避免最先返回的平台占满首屏。
                    tracks.AddRange(shelf.Tracks.Take(4));
                    playlists.AddRange(shelf.Playlists.Take(3));
                    albums.AddRange(shelf.Albums.Take(3));
                    pending.Add(shelf);
                }
                else
                {
                    tracks.AddRange(shelf.Tracks);
                    playlists.AddRange(shelf.Playlists);
                    albums.AddRange(shelf.Albums);
                }
                Publish();
            }
            completed = true;
        }
        catch (Exception e) when (e is HttpRequestException or IOException or OperationCanceledException)
        {
            if (Current()) System.Diagnostics.Trace.TraceWarning("推荐读取失败 {0}", e.GetType().Name);
        }
        finally
        {
            if (Current())
            {
                if (pending.Count > 0)
                {
                    tracks.AddRange(pending.SelectMany(s => s.Tracks.Skip(4)));
                    playlists.AddRange(pending.SelectMany(s => s.Playlists.Skip(3)));
                    albums.AddRange(pending.SelectMany(s => s.Albums.Skip(3)));
                    Publish(final: true);
                }
                else if (!received && (_displayedSource != selected
                    || (completed && (failed.Count == 0 || (previous is not null && succeeded.Count > 0)))))
                {
                    Publish(final: true);
                }
                if (!received && (!completed || failed.Count > 0)) StatusMessage = refreshError;
                else if (StatusMessage == refreshError) StatusMessage = string.Empty;
                IsLoadingHome = false;
                NotifyHomeContentChanged();
            }
            if (_recommendRequest == request) _recommendRequest = null;
        }
    }

    private static void ReconcileRows<T>(ObservableCollection<T> target, IReadOnlyList<T> items) where T : class
    {
        for (var i = 0; i < items.Count; i++)
        {
            if (i >= target.Count) target.Add(items[i]);
            else if (!ReferenceEquals(target[i], items[i])) target[i] = items[i];
        }
        while (target.Count > items.Count) target.RemoveAt(target.Count - 1);
    }
}
