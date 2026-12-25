// 分开刷新插件目录、账号和云歌单，避免慢速平台阻塞本地内容或覆盖较新的刷新。

using System.Diagnostics;
using System.Net.Http;
using System.Text.Json;
using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly SemaphoreSlim _playlistSlots = new(3);
    private CancellationTokenSource? _playlistRequest;
    private int _pluginVersion;
    private int _accountVersion;
    private int _catalogVersion;
    private bool _checkingCatalog;
    private bool _isLoadingCatalog = true;
    private DateTimeOffset _nextPluginCheck;
    private static readonly TimeSpan PluginCheckInterval = TimeSpan.FromMinutes(30);
    private static readonly TimeSpan PluginRetryInterval = TimeSpan.FromMinutes(5);

    public bool IsLoadingCatalog
    {
        get => _isLoadingCatalog;
        private set
        {
            if (SetField(ref _isLoadingCatalog, value))
            {
                OnPropertyChanged(nameof(CatalogLoadingVisibility));
                OnPropertyChanged(nameof(NoRepoFeedVisibility));
            }
        }
    }

    public Visibility CatalogLoadingVisibility =>
        IsLoadingCatalog && RepoFeedItems.Count == 0 ? Visibility.Visible : Visibility.Collapsed;

    public async Task RefreshPluginsAsync()
    {
        var version = ++_pluginVersion;
        try
        {
            var plugins = await _bridge.ListPluginsAsync();
            if (version != _pluginVersion) return;
            ReconcileRows(Plugins, plugins);
            UpdateCatalogRows();
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            if (version == _pluginVersion) CatalogFeedback = "暂时无法刷新已安装插件";
        }
    }

    public Task RefreshPlatformAccountsAsync(string? signedInSource = null)
    {
        // 登录成功到账号摘要返回期间也不能显示旧账号的数据。
        if (signedInSource is not null)
            ForgetCloudLibraries(id => id.Equals(signedInSource, StringComparison.OrdinalIgnoreCase));
        return Task.WhenAll(RefreshAccountRowsAsync(), RefreshDirectoryAsync());
    }

    private const string CachedCatalogNotice = "未能获取最新目录，当前显示缓存，请稍后刷新";

    private async Task<bool> RefreshDirectoryAsync(bool refresh = false)
    {
        if (!refresh && _checkingCatalog) return false;
        if (refresh) _nextPluginCheck = DateTimeOffset.UtcNow + PluginRetryInterval;
        var version = ++_catalogVersion;
        if (RepoFeedItems.Count == 0) IsLoadingCatalog = true;
        try
        {
            var snapshot = await _bridge.Plugins.GetBootstrapAsync(refresh);
            if (version != _catalogVersion) return false;
            ApplyBootstrapSnapshot(snapshot);
            if (refresh && !snapshot.Stale) _nextPluginCheck = DateTimeOffset.UtcNow + PluginCheckInterval;
            return !snapshot.Stale;
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            if (version != _catalogVersion) return false;
            CatalogFeedback = RepoFeedItems.Count > 0
                ? "刷新目录失败，已保留上次结果，请稍后重试"
                : "刷新目录失败，请检查网络和插件源后重试";
            return false;
        }
        finally
        {
            if (version == _catalogVersion) IsLoadingCatalog = false;
        }
    }

    // 自动检查只读取插件清单和目录。手动检查、换源或安装开始后，丢弃旧请求的迟到结果。
    public async Task CheckPluginUpdatesIfDueAsync(DateTimeOffset now)
    {
        if (!BridgeOnline || !CanManageCatalog || now < _nextPluginCheck) return;
        _nextPluginCheck = now + PluginRetryInterval;
        var catalogVersion = _catalogVersion;
        var pluginVersion = _pluginVersion;
        var bridgeUrl = BridgeUrl;
        try
        {
            var local = _bridge.ListPluginsAsync();
            var remote = _bridge.Plugins.GetBootstrapAsync(refresh: true);
            await Task.WhenAll(local, remote);
            if (!BridgeOnline || !CanManageCatalog || bridgeUrl != BridgeUrl ||
                catalogVersion != _catalogVersion || pluginVersion != _pluginVersion) return;
            var snapshot = await remote;
            if (snapshot.Stale || snapshot.HasError) return;
            var showingSummary = CatalogFeedback == CatalogCheckSummary();
            ReconcileRows(Plugins, await local);
            ApplyBootstrapSnapshot(snapshot, keepInput: true);
            if (showingSummary) CatalogFeedback = CatalogCheckSummary();
            _nextPluginCheck = now + PluginCheckInterval;
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            Trace.TraceWarning("自动检查插件更新失败 {0}", ex.GetType().Name);
        }
    }

    private async Task RefreshAccountRowsAsync(bool refreshLikes = false)
    {
        using var progress = BeginLibraryRefresh();
        var version = ++_accountVersion;
        _playlistRequest?.Cancel();
        List<PlatformAccountItem> accounts;
        Dictionary<string, string> owners;
        try
        {
            (accounts, owners) = await _bridge.Auth.FetchAccountSnapshotAsync();
        }
        catch (InvalidOperationException)
        {
            if (version == _accountVersion) CatalogFeedback = "未能刷新平台账号，已保留上次结果";
            return;
        }
        if (version != _accountVersion) return;
        var sources = accounts.Where(p => p.Enabled && p.LoggedIn && p.HasLibrary)
            .Select(p => p.SourceId).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        // 缺少稳定账号或会话标识时不能用相同昵称推断是原账号。
        ForgetCloudLibraries(id => !sources.Contains(id, StringComparer.OrdinalIgnoreCase)
            || !owners.TryGetValue(id, out var owner) || _cloudLibraries[id].Owner != owner);
        foreach (var id in sources)
            _cloudLibraries.TryAdd(id, new CloudLibrary(id, owners.GetValueOrDefault(id)));
        ReconcileRows(PlatformAccounts, accounts);
        OnPropertyChanged(nameof(LoggedInSummaryBadge));
        OnPropertyChanged(nameof(DesktopClientStatusText));
        NotifyCatalogStateChanged();
        progress.Syncing();
        await RefreshCloudLibraryAsync(refreshLikes);
    }

    public async Task RefreshCloudPlaylistsAsync()
    {
        using var progress = BeginLibraryRefresh();
        progress.Syncing();
        await RefreshCloudLibraryAsync(refreshLikes: true);
    }

    private void ForgetPluginLibraries(string pluginId)
    {
        _accountVersion++;
        var sources = PlatformAccounts.Where(p => p.EffectivePluginId.Equals(pluginId, StringComparison.OrdinalIgnoreCase))
            .Select(p => p.SourceId).ToHashSet(StringComparer.OrdinalIgnoreCase);
        ForgetCloudLibraries(sources.Contains);
    }

    private void ForgetCloudLibraries(Func<string, bool> shouldRemove)
    {
        var removed = _cloudLibraries.Keys.Where(shouldRemove).ToHashSet(StringComparer.OrdinalIgnoreCase);
        if (removed.Count == 0) return;
        _playlistRequest?.Cancel();
        foreach (var id in removed)
        {
            if (_cloudLibraries.Remove(id, out var old)) old.Request?.Cancel();
        }
        _cloudPlaylists.RemoveAll(p => removed.Contains(p.SourceId));
        if (ActivePlaylist is { IsCloud: true } playlist && removed.Contains(playlist.SourceId))
        {
            ActivePlaylistTracks.Clear();
            if (ActivePage == "playlist") CloseActivePlaylist();
            else
            {
                IsLoadingPlaylist = false;
                ActivePlaylist = null;
            }
        }
        RebuildUserPlaylists();
        RebuildLikedSongs();
        NotifyLikedActions();
    }

    private async Task RefreshCloudLibraryAsync(bool refreshLikes)
    {
        _playlistRequest?.Cancel();
        using var request = new CancellationTokenSource();
        _playlistRequest = request;
        RebuildUserPlaylists();
        try
        {
            // 先让轻量歌单摘要进入并发队列，喜欢列表在同一平台的摘要之后补齐。
            var sources = _cloudLibraries.Values.ToArray();
            await Task.WhenAll(sources.Select(async source =>
            {
                await RefreshPlaylistSourceAsync(source.SourceId, request.Token);
                if (request.IsCancellationRequested || !IsCurrentLibrary(source)) return;
                if (refreshLikes || source.Songs is null || source.Pending is not null)
                    await RefreshLikesAsync(source);
            }));
        }
        finally
        {
            if (_playlistRequest == request) _playlistRequest = null;
        }
    }

    private async Task RefreshPlaylistSourceAsync(string sourceId, CancellationToken token)
    {
        try
        {
            await _playlistSlots.WaitAsync(token);
            try
            {
                var (rows, _) = await _bridge.Auth.FetchLibraryAsync(sourceId, summary: true, cancellationToken: token);
                if (!token.IsCancellationRequested) MergeCloudPlaylists(sourceId, rows);
            }
            finally
            {
                _playlistSlots.Release();
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
            // 新一轮刷新已接管界面。
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            Trace.TraceWarning("歌单摘要刷新失败 {0} {1}", sourceId, ex.GetType().Name);
            if (!token.IsCancellationRequested) CatalogFeedback = "部分平台歌单未能刷新，已保留上次结果";
        }
    }

    private static bool IsRefreshFailure(Exception ex) =>
        ex is HttpRequestException or OperationCanceledException or JsonException or InvalidOperationException
            or System.IO.IOException or FormatException or KeyNotFoundException;
}
