// Windows 主视图模型插件中心与脱敏分部：处理按需点击下载、批量更新、插件卸载与截图脱敏。

using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.Views;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private bool ConfirmCommunityDisclaimerIfNeeded()
    {
        if (DisclaimerAccepted) return true;
        var dlg = new CommunityDisclaimerDialog();
        var owner = Application.Current?.MainWindow;
        if (owner is { IsLoaded: true, IsVisible: true })
        {
            dlg.Owner = owner;
        }
        else
        {
            dlg.WindowStartupLocation = WindowStartupLocation.CenterScreen;
        }
        if (dlg.ShowDialog() != true) return false;
        DisclaimerAccepted = true;
        return true;
    }

    private bool _canManageCatalog = true;
    public bool CanManageCatalog
    {
        get => _canManageCatalog;
        private set => SetField(ref _canManageCatalog, value);
    }

    private bool _catalogIsStale;
    private string _forceUpdateState = "idle";
    private string _forceUpdateMessage = string.Empty;
    private long _lastSyncedForceUpdateRev;
    private bool _pollingForceUpdate;

    public string ForceUpdateMessage => !string.IsNullOrWhiteSpace(_forceUpdateMessage)
        ? _forceUpdateMessage
        : _forceUpdateState == "failed"
            ? "插件更新失败，请重试"
            : "正在更新必要插件…";

    public Visibility ForceUpdateBannerVisibility =>
        _forceUpdateState is "updating" or "failed" ? Visibility.Visible : Visibility.Collapsed;

    public Visibility ForceUpdateRetryVisibility =>
        _forceUpdateState == "failed" ? Visibility.Visible : Visibility.Collapsed;

    private void ApplyForceUpdateStatus(BridgePluginClient.PluginForceUpdateStatusPayload? status)
    {
        if (status is null) return;
        var prev = _forceUpdateState;
        _forceUpdateState = status.State;
        _forceUpdateMessage = status.Message;
        OnPropertyChanged(nameof(ForceUpdateMessage));
        OnPropertyChanged(nameof(ForceUpdateBannerVisibility));
        OnPropertyChanged(nameof(ForceUpdateRetryVisibility));
        if (status.State == "updating" && !_pollingForceUpdate)
        {
            _ = PollForceUpdateUntilSettledAsync();
        }
        else if (status.State == "up_to_date" && status.UpdatedCount > 0 && status.Revision > _lastSyncedForceUpdateRev)
        {
            _lastSyncedForceUpdateRev = status.Revision;
            if (prev is "updating" or "failed")
            {
                CatalogFeedback = string.IsNullOrWhiteSpace(status.Message)
                    ? $"已自动更新 {status.UpdatedCount} 个插件至最新版本"
                    : status.Message;
                StatusMessage = CatalogFeedback;
            }
            _ = RefreshAfterForceUpdateAsync();
        }
        else if (status.State == "failed" && prev != "failed")
        {
            CatalogFeedback = ForceUpdateMessage;
            StatusMessage = ForceUpdateMessage;
        }
    }

    private async Task PollForceUpdateUntilSettledAsync()
    {
        if (_pollingForceUpdate) return;
        _pollingForceUpdate = true;
        try
        {
            while (BridgeOnline && _forceUpdateState is "updating" or "checking")
            {
                await Task.Delay(1200);
                var next = await _bridge.Plugins.GetPluginUpdateStatusAsync();
                if (next is null) break;
                ApplyForceUpdateStatus(next);
            }
        }
        catch
        {
            // 下次目录刷新会重新同步状态
        }
        finally
        {
            _pollingForceUpdate = false;
        }
    }

    private async Task RefreshAfterForceUpdateAsync()
    {
        await RefreshPluginsAsync();
        await RefreshPlatformAccountsAsync();
        await RefreshRecommendAsync();
    }

    public async Task RetryForcePluginUpdateAsync()
    {
        if (!BridgeOnline) return;
        _forceUpdateState = "updating";
        _forceUpdateMessage = "正在更新必要插件…";
        OnPropertyChanged(nameof(ForceUpdateMessage));
        OnPropertyChanged(nameof(ForceUpdateBannerVisibility));
        OnPropertyChanged(nameof(ForceUpdateRetryVisibility));
        try
        {
            var next = await _bridge.Plugins.TriggerForcePluginUpdateAsync();
            ApplyForceUpdateStatus(next);
            if (next is { State: not "failed" }) await RefreshAfterForceUpdateAsync();
        }
        catch (Exception ex)
        {
            _forceUpdateState = "failed";
            _forceUpdateMessage = $"插件更新失败，请重试（{ex.Message}）";
            OnPropertyChanged(nameof(ForceUpdateMessage));
            OnPropertyChanged(nameof(ForceUpdateBannerVisibility));
            OnPropertyChanged(nameof(ForceUpdateRetryVisibility));
        }
    }

    public int PluginUpdateCount { get; private set; }
    public Visibility PluginUpdatesVisibility => PluginUpdateCount > 0 ? Visibility.Visible : Visibility.Collapsed;
    public string PluginUpdateBadge => PluginUpdateCount > 99 ? "插件更新 99+" : $"插件更新 {PluginUpdateCount}";
    public string PluginUpdateSummary => $"{PluginUpdateCount} 个插件可更新";
    public string PluginUpdateDetails { get; private set; } = string.Empty;

    private void UpdatePluginReminder()
    {
        // 以本机清单确认安装状态。多个账号或音源可能属于同一个插件。
        var updates = RepoFeedItems
            .Where(item => !_catalogIsStale && item.UpdateAvailable &&
                Plugins.Any(plugin => plugin.Id == item.Id && !string.IsNullOrWhiteSpace(plugin.Version)))
            .DistinctBy(item => item.Id)
            .ToArray();
        var details = string.Join(Environment.NewLine, updates.Select(item => $"{item.Name}  {item.VersionBadge}"));
        if (PluginUpdateCount == updates.Length && PluginUpdateDetails == details) return;
        PluginUpdateCount = updates.Length;
        PluginUpdateDetails = details;
        OnPropertyChanged(nameof(PluginUpdateCount));
        OnPropertyChanged(nameof(PluginUpdatesVisibility));
        OnPropertyChanged(nameof(PluginUpdateBadge));
        OnPropertyChanged(nameof(PluginUpdateSummary));
        OnPropertyChanged(nameof(PluginUpdateDetails));
    }

    // 清单、目录和账号独立刷新，任一返回时都按插件 ID 重新关联，避免把声源 ID 当成插件 ID。
    private void UpdateCatalogRows()
    {
        foreach (var entry in RepoFeedItems)
            entry.ApplyManifestVersion(Plugins.FirstOrDefault(p => p.Id == entry.Id)?.Version);
        UpdatePluginReminder();
        var linked = new HashSet<PluginRepoPluginItem>();
        foreach (var account in PlatformAccounts)
        {
            var id = account.EffectivePluginId;
            var entry = RepoFeedItems.FirstOrDefault(p => p.Id == id);
            var version = Plugins.FirstOrDefault(p => p.Id == id)?.Version;
            if (string.IsNullOrWhiteSpace(version)) version = entry?.InstalledVersion;
            var update = entry is { Installed: true, UpdateAvailable: true } ? entry : null;
            account.SetInstalledPlugin(version, update);
            if (update is not null) linked.Add(update);
        }
        // 停用或不提供账号入口的插件仍可在下方列表中更新。
        ReconcileRows(AvailableRepoItems, RepoFeedItems.Where(p =>
            !p.Installed || (p.UpdateAvailable && !linked.Contains(p))).ToArray());
        OnPropertyChanged(nameof(HasDownloadableRepoItemsVisibility));
        OnPropertyChanged(nameof(HasAdditionalPlatformsVisibility));
        OnPropertyChanged(nameof(CatalogBatchLabel));
        OnPropertyChanged(nameof(AllCatalogInstalledVisibility));
        OnPropertyChanged(nameof(AllCatalogInstalledSummary));
    }

    public Task DownloadAllPendingRepoPluginsAsync() => InstallCatalogItemsAsync(RepoFeedItems);

    public Task InstallSelectedRepoPluginsAsync() => InstallCatalogItemsAsync(RepoFeedItems.Where(p => p.Selected));

    public Task ConnectSingleCatalogPlatformAsync(PluginRepoPluginItem item) => InstallCatalogItemsAsync([item]);

    private async Task InstallCatalogItemsAsync(IEnumerable<PluginRepoPluginItem> items)
    {
        if (!CanManageCatalog) return;
        var pending = items.Where(p => RepoFeedItems.Contains(p) && !p.IsDownloading &&
            (!p.Installed || p.UpdateAvailable)).ToArray();
        if (pending.Length == 0 || !ConfirmCommunityDisclaimerIfNeeded()) return;
        var action = pending[0].UpdateAvailable ? "更新" : "安装";
        CanManageCatalog = false;
        foreach (var p in pending) p.IsDownloading = true;
        try
        {
            var result = await _bridge.Plugins.ConnectBootstrapPlatformsAsync(
                pending.Select(p => p.Id), acceptDisclaimer: true);
            if (result.Installed > 0)
            {
                await RefreshPluginsAsync();
                await RefreshPlatformAccountsAsync();
                await RefreshRecommendAsync();
                _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
            }
            if (result.Error is not null)
                CatalogFeedback = pending.Length == 1 ? $"「{pending[0].Name}」{action}失败，{result.Error}"
                    : $"安装未全部成功，已确认 {result.Installed}/{result.Requested} 个插件，{result.Error}";
            else if (pending.Any(p => p.UpdateAvailable || !p.Installed))
                CatalogFeedback = "已收到安装回执，但本机尚未确认目标版本，请重新检查更新";
            else if (pending.Length == 1)
                CatalogFeedback = $"「{pending[0].Name}」{action}完成";
            else
                CatalogFeedback = $"已完成 {result.Installed} 个插件的安装或更新";
            if (result.Stale) CatalogFeedback += "（本次使用缓存目录）";
            StatusMessage = CatalogFeedback;
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"安装或更新插件失败，{ex.Message}";
        }
        finally
        {
            foreach (var p in pending) p.IsDownloading = false;
            CanManageCatalog = true;
        }
    }

    public async Task UninstallPlatformAsync(PlatformAccountItem platform)
    {
        if (await _bridge.UninstallPluginAsync(platform.EffectivePluginId))
        {
            ForgetPluginLibraries(platform.EffectivePluginId);
            if (string.Equals(SelectedPlatformId, platform.SourceId, StringComparison.OrdinalIgnoreCase))
            {
                SelectedPlatformId = "aggregate";
            }
            if (string.Equals(SearchPlatformId, platform.SourceId, StringComparison.OrdinalIgnoreCase))
            {
                SearchPlatformId = "aggregate";
            }
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            CatalogFeedback = $"已卸载「{platform.Name}」并清理本地会话与沙盒文件";
            StatusMessage = CatalogFeedback;
        }
        else
        {
            CatalogFeedback = $"卸载「{platform.Name}」失败";
        }
    }

    public async Task UninstallCatalogPlatformAsync(PluginRepoPluginItem item)
    {
        if (await _bridge.UninstallPluginAsync(item.Id))
        {
            ForgetPluginLibraries(item.Id);
            if (string.Equals(SelectedPlatformId, item.Id, StringComparison.OrdinalIgnoreCase))
            {
                SelectedPlatformId = "aggregate";
            }
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            CatalogFeedback = $"已卸载「{item.Name}」";
            StatusMessage = CatalogFeedback;
        }
    }

    /// 公开文档截图前仅对当前登录用户的个人身份信息脱敏，保留真实曲目与封面。
    public void AnonymizeUserIdentityForScreenshot()
    {
        var realNicks = PlatformAccounts
            .Where(p => p.LoggedIn && !string.IsNullOrWhiteSpace(p.Nickname))
            .Select(p => p.Nickname.Trim())
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .OrderByDescending(n => n.Length)
            .ToList();

        for (var i = 0; i < PlatformAccounts.Count; i++)
        {
            var p = PlatformAccounts[i];
            if (!p.LoggedIn) continue;
            PlatformAccounts[i] = new PlatformAccountItem
            {
                SourceId = p.SourceId,
                PluginId = p.PluginId,
                Name = p.Name,
                ShortName = p.ShortName,
                Description = p.Description,
                BrandColor = p.BrandColor,
                Glyph = p.Glyph,
                IconUrl = p.IconUrl,
                Order = p.Order,
                BuiltIn = p.BuiltIn,
                Enabled = p.Enabled,
                Supported = p.Supported,
                LoggedIn = true,
                SupportsQr = p.SupportsQr,
                SupportsSms = p.SupportsSms,
                SupportsPassword = p.SupportsPassword,
                SupportsLocalQuick = p.SupportsLocalQuick,
                SupportsCookie = p.SupportsCookie,
                SupportsWebLogin = p.SupportsWebLogin,
                AuthorizationBridgeUrl = p.AuthorizationBridgeUrl,
                WebLoginAuthorizeUrl = p.WebLoginAuthorizeUrl,
                WebLoginUrl = p.WebLoginUrl,
                WebLoginTitle = p.WebLoginTitle,
                WebLoginHint = p.WebLoginHint,
                WebLoginExtractScript = p.WebLoginExtractScript,
                WebLoginTokenLabel = p.WebLoginTokenLabel,
                CustomLoginButtonLabel = p.CustomLoginButtonLabel,
                HasLibrary = p.HasLibrary,
                Nickname = "Coda 听友",
                AvatarUrl = null,
                MembershipLabel = p.MembershipLabel,
                QrChannels = p.QrChannels,
            };
        }

        void ScrubPlaylists(IEnumerable<UserPlaylistItem> list)
        {
            foreach (var pl in list)
            {
                var name = pl.Name ?? string.Empty;
                foreach (var nick in realNicks)
                {
                    name = name.Replace($"@{nick}的", string.Empty, StringComparison.OrdinalIgnoreCase);
                    name = name.Replace($"{nick}的", string.Empty, StringComparison.OrdinalIgnoreCase);
                    name = name.Replace($"@{nick}", string.Empty, StringComparison.OrdinalIgnoreCase);
                    name = name.Replace(nick, string.Empty, StringComparison.OrdinalIgnoreCase);
                }
                name = name.Trim();
                if (name.StartsWith("喜欢的音乐", StringComparison.Ordinal)) name = "我" + name;
                else if (name.StartsWith("的", StringComparison.Ordinal) && name.Length > 1) name = name[1..].Trim();
                pl.Name = string.IsNullOrWhiteSpace(name) ? "精选私藏歌单" : name;

                if (!string.IsNullOrWhiteSpace(pl.Copywriter))
                {
                    var cw = pl.Copywriter;
                    foreach (var nick in realNicks) cw = cw.Replace(nick, "Coda 听友", StringComparison.OrdinalIgnoreCase);
                    pl.Copywriter = cw;
                }
            }
        }

        ScrubPlaylists(_cloudPlaylists);
        ScrubPlaylists(_localPlaylists);
        ScrubPlaylists(RecommendPlaylists);
        // 截图脱敏修改的是同一个对象，强制重建可见卡片，避免残留旧昵称。
        System.Windows.Data.CollectionViewSource.GetDefaultView(RecommendPlaylists).Refresh();
        GroupedUserPlaylists.Clear();
        RebuildUserPlaylists();
        NotifyCatalogStateChanged();
        NotifyHomeContentChanged();
    }
}
