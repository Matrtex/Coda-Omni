// 分开刷新插件目录、账号和云歌单，避免慢速平台阻塞本地内容或覆盖较新的刷新。

using System.Diagnostics;
using System.Net.Http;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly SemaphoreSlim _playlistSlots = new(3);
    private CancellationTokenSource? _playlistRequest;
    private Dictionary<string, string> _playlistOwners = new(StringComparer.OrdinalIgnoreCase);
    private int _pluginVersion;
    private int _accountVersion;
    private int _catalogVersion;
    private bool _checkingCatalog;
    private DateTimeOffset _nextPluginCheck;
    private static readonly TimeSpan PluginCheckInterval = TimeSpan.FromMinutes(30);
    private static readonly TimeSpan PluginRetryInterval = TimeSpan.FromMinutes(5);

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

    public Task RefreshPlatformAccountsAsync() =>
        Task.WhenAll(RefreshAccountRowsAsync(), RefreshDirectoryAsync());

    private const string CachedCatalogNotice = "未能获取最新目录，当前显示缓存，请稍后刷新";

    private async Task<bool> RefreshDirectoryAsync(bool refresh = false)
    {
        if (!refresh && _checkingCatalog) return false;
        if (refresh) _nextPluginCheck = DateTimeOffset.UtcNow + PluginRetryInterval;
        var version = ++_catalogVersion;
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

    private async Task RefreshAccountRowsAsync()
    {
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
        // 同平台切换账号后，旧歌单不能在新账号下保留到网络请求完成。
        _cloudPlaylists.RemoveAll(p => !owners.TryGetValue(p.SourceId, out var owner)
            || _playlistOwners.GetValueOrDefault(p.SourceId) != owner);
        _playlistOwners = owners;
        ReconcileRows(PlatformAccounts, accounts);
        OnPropertyChanged(nameof(LoggedInSummaryBadge));
        OnPropertyChanged(nameof(DesktopClientStatusText));
        NotifyCatalogStateChanged();
        await RefreshCloudPlaylistsAsync();
    }

    public async Task RefreshCloudPlaylistsAsync()
    {
        _playlistRequest?.Cancel();
        using var request = new CancellationTokenSource();
        _playlistRequest = request;
        var sources = PlatformAccounts.Where(p => p.Enabled && p.LoggedIn && p.HasLibrary)
            .Select(p => p.SourceId).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        _cloudPlaylists.RemoveAll(p => !sources.Contains(p.SourceId, StringComparer.OrdinalIgnoreCase));
        RebuildUserPlaylists();
        try
        {
            await Task.WhenAll(sources.Select(id => RefreshPlaylistSourceAsync(id, request.Token)));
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
