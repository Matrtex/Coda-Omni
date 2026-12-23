// Windows 主视图模型平台与账号域：内置多平台管理、启停切换、扫码登录、歌单同步与折叠扩展实验室状态。

using System.Collections.ObjectModel;
using System.IO;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string _repoUrlInput = string.Empty;
    private string _selectedPlatformId = "aggregate";
    private string _catalogName = string.Empty;
    private string _catalogFeedback = string.Empty;
    private string _discoveryMode = "community";
    private bool _catalogConfigured;
    private bool _disclaimerAccepted;
    private bool _isLightTheme;
    private bool _showAdvancedExtensions;

    public ObservableCollection<PlatformAccountItem> PlatformAccounts { get; } = new();
    public ObservableCollection<PluginRepoPluginItem> RepoFeedItems { get; } = new();
    public ObservableCollection<PluginRepoPluginItem> AvailableRepoItems { get; } = new();

    public IEnumerable<PlatformAccountItem> EnabledPlatforms => PlatformAccounts.Where(p => p.Enabled);

    public string RepoUrlInput
    {
        get => _repoUrlInput;
        set => SetField(ref _repoUrlInput, value);
    }

    public string SelectedPlatformId
    {
        get => _selectedPlatformId;
        set
        {
            if (SetField(ref _selectedPlatformId, value))
            {
                OnPropertyChanged(nameof(HomeHeaderTitle));
                OnPropertyChanged(nameof(HomePlatformSubtitle));
                OnPropertyChanged(nameof(SelectedSourceSelectorName));
                OnPropertyChanged(nameof(SelectedSourceSelectorBadge));
                OnPropertyChanged(nameof(SelectedSourceDotBrush));
                OnPropertyChanged(nameof(SelectedSourceDotVisibility));
                OnPropertyChanged(nameof(SelectedSourceAllGlyphVisibility));
                OnPropertyChanged(nameof(ClearPlatformFilterVisibility));
                OnPropertyChanged(nameof(ActiveAccountAvatarUrl));
                OnPropertyChanged(nameof(HasActiveAccountAvatarVisibility));
                OnPropertyChanged(nameof(NoActiveAccountAvatarVisibility));
                OnPropertyChanged(nameof(EmptyHomeOfflineTitle));
                OnPropertyChanged(nameof(EmptyHomeOfflineDesc));
                OnPropertyChanged(nameof(EmptyHomeBackAllVisibility));
                RebuildUserPlaylists();
                SavePersistedSettings();
            }
        }
    }

    public string HomeHeaderTitle => SelectedPlatformId == "aggregate"
        ? "主页"
        : (PlatformAccounts.FirstOrDefault(p => p.SourceId == SelectedPlatformId)?.Name ?? "主页");

    public string HomePlatformSubtitle => SelectedPlatformId == "aggregate"
        ? "全平台声源聚合推荐"
        : $"正在浏览 {HomeHeaderTitle} 音源";

    public string SelectedSourceSelectorName => SelectedPlatformId == "aggregate"
        ? "全部声源"
        : (PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase))?.Name ?? "全部声源");

    public string SelectedSourceSelectorBadge
    {
        get
        {
            if (SelectedPlatformId == "aggregate")
            {
                var count = PlatformAccounts.Count(p => p.Enabled);
                return count > 0 ? $"{count} 源" : string.Empty;
            }
            var cur = PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase));
            return cur is { LoggedIn: true } ? "已登录" : string.Empty;
        }
    }

    public System.Windows.Media.Brush SelectedSourceDotBrush
    {
        get
        {
            var cur = PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase));
            if (cur is not null) return cur.BrandBrush;
            var fallback = new System.Windows.Media.SolidColorBrush(System.Windows.Media.Color.FromRgb(0x9A, 0x9E, 0xA8));
            fallback.Freeze();
            return fallback;
        }
    }

    public Visibility SelectedSourceDotVisibility =>
        SelectedPlatformId != "aggregate" ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SelectedSourceAllGlyphVisibility =>
        SelectedPlatformId == "aggregate" ? Visibility.Visible : Visibility.Collapsed;

    public Visibility ClearPlatformFilterVisibility =>
        SelectedPlatformId != "aggregate" ? Visibility.Visible : Visibility.Collapsed;

    public string AccountPillLabel
    {
        get
        {
            var logged = PlatformAccounts.Where(p => p.LoggedIn).ToList();
            if (logged.Count == 1)
            {
                var nick = string.IsNullOrWhiteSpace(logged[0].Nickname) ? logged[0].ShortName : logged[0].Nickname;
                return nick;
            }
            if (logged.Count > 1) return $"已登录 {logged.Count} 个平台";
            return "登录账号";
        }
    }

    public string? ActiveAccountAvatarUrl
    {
        get
        {
            if (SelectedPlatformId != "aggregate")
            {
                var current = PlatformAccounts.FirstOrDefault(p =>
                    string.Equals(p.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase)
                    && p.LoggedIn && !string.IsNullOrWhiteSpace(p.AvatarUrl));
                if (current is not null) return current.AvatarUrl;
            }
            return PlatformAccounts
                .FirstOrDefault(p => p.LoggedIn && !string.IsNullOrWhiteSpace(p.AvatarUrl))
                ?.AvatarUrl;
        }
    }

    public Visibility HasActiveAccountAvatarVisibility =>
        !string.IsNullOrWhiteSpace(ActiveAccountAvatarUrl) ? Visibility.Visible : Visibility.Collapsed;

    public Visibility NoActiveAccountAvatarVisibility =>
        string.IsNullOrWhiteSpace(ActiveAccountAvatarUrl) ? Visibility.Visible : Visibility.Collapsed;

    public bool IsLightTheme
    {
        get => _isLightTheme;
        set
        {
            if (SetField(ref _isLightTheme, value))
            {
                OnPropertyChanged(nameof(ThemeToggleLabel));
                SavePersistedSettings();
            }
        }
    }

    public string ThemeToggleLabel => IsLightTheme ? "深色" : "浅色";

    public string CatalogName
    {
        get => _catalogName;
        set => SetField(ref _catalogName, value);
    }

    public bool CatalogConfigured
    {
        get => _catalogConfigured;
        private set
        {
            if (SetField(ref _catalogConfigured, value))
            {
                OnPropertyChanged(nameof(NoRepoFeedVisibility));
            }
        }
    }

    public bool DisclaimerAccepted
    {
        get => _disclaimerAccepted;
        set => SetField(ref _disclaimerAccepted, value);
    }

    public string DiscoveryMode
    {
        get => _discoveryMode;
        private set
        {
            if (SetField(ref _discoveryMode, value))
            {
                OnPropertyChanged(nameof(CatalogSubtitleText));
                OnPropertyChanged(nameof(IsCustomDiscoveryVisibility));
            }
        }
    }

    public string CatalogSubtitleText => string.Equals(DiscoveryMode, "custom", StringComparison.OrdinalIgnoreCase)
        ? "当前使用自定义扩展源；点击下方「点击下载」即可将对应平台扩展装入本机沙盒运行。"
        : "已通过开放社区协议自动发现第三方扩展，按需点击下载到本机沙盒运行，零配置即装即用。";

    public Visibility IsCustomDiscoveryVisibility =>
        string.Equals(DiscoveryMode, "custom", StringComparison.OrdinalIgnoreCase)
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string CatalogFeedback
    {
        get => _catalogFeedback;
        set
        {
            if (SetField(ref _catalogFeedback, value))
            {
                OnPropertyChanged(nameof(HasCatalogFeedbackVisibility));
            }
        }
    }

    public bool ShowAdvancedExtensions
    {
        get => _showAdvancedExtensions;
        set
        {
            if (SetField(ref _showAdvancedExtensions, value))
            {
                OnPropertyChanged(nameof(AdvancedExtensionsVisibility));
                OnPropertyChanged(nameof(AdvancedToggleLabel));
            }
        }
    }

    public Visibility AdvancedExtensionsVisibility => ShowAdvancedExtensions ? Visibility.Visible : Visibility.Collapsed;
    public string AdvancedToggleLabel => ShowAdvancedExtensions
        ? "收起高级选项 ▴"
        : "高级选项 · 自定义源与本地导入 ▾";

    public Visibility AllCatalogInstalledVisibility =>
        RepoFeedItems.Count > 0 && AvailableRepoItems.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    public string AllCatalogInstalledSummary =>
        $"全部 {RepoFeedItems.Count} 个社区平台已安装";

    private bool HasAnyHomeFeed =>
        RecommendTracks.Count > 0 || RecommendPlaylists.Count > 0 || RecommendAlbums.Count > 0 || LocalTracks.Count > 0;
    private bool IsSingleSourceEmpty =>
        BridgeOnline && !string.Equals(SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

    public Visibility HasHomeContentVisibility => HasAnyHomeFeed ? Visibility.Visible : Visibility.Collapsed;
    public Visibility EmptyHomeVisibility => (!IsLoadingHome && !HasAnyHomeFeed) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility EmptyHomeNeedPluginsVisibility =>
        (!IsLoadingHome && !HasAnyHomeFeed && PlatformAccounts.Count == 0) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility EmptyHomeOfflineVisibility =>
        (!IsLoadingHome && !HasAnyHomeFeed && PlatformAccounts.Count > 0) ? Visibility.Visible : Visibility.Collapsed;
    public string EmptyHomeOfflineTitle => IsSingleSourceEmpty ? $"{SelectedSourceSelectorName} 暂时无法拉取推荐" : "当前处于离线状态";
    public string EmptyHomeOfflineDesc => IsSingleSourceEmpty
        ? "该音乐声源当前网络请求超时或暂未返回推荐数据，请稍后重试，或切换回全部声源浏览。"
        : "暂时无法拉取在线音乐平台推荐，请检查网络连接后点击刷新，或直接导入本地无损音频聆听。";
    public Visibility EmptyHomeBackAllVisibility => IsSingleSourceEmpty ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasPlatformsVisibility => PlatformAccounts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility NoPlatformsVisibility => PlatformAccounts.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasRepoFeedVisibility => RepoFeedItems.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility NoRepoFeedVisibility => RepoFeedItems.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasDownloadableRepoItemsVisibility =>
        RepoFeedItems.Any(x => !x.Installed || x.UpdateAvailable) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ShowDesktopClientBannerVisibility =>
        PlatformAccounts.Any(p => p.SupportsLocalQuick) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasCatalogFeedbackVisibility =>
        string.IsNullOrWhiteSpace(CatalogFeedback) ? Visibility.Collapsed : Visibility.Visible;

    public void NotifyHomeContentChanged()
    {
        OnPropertyChanged(nameof(FeaturedTracks));
        OnPropertyChanged(nameof(PickTracks));
        OnPropertyChanged(nameof(RecentAlbumTracks));
        OnPropertyChanged(nameof(HasRecommendPlaylistsVisibility));
        OnPropertyChanged(nameof(RecommendPlaylistsTitle));
        OnPropertyChanged(nameof(RecommendPlaylistsCountText));
        OnPropertyChanged(nameof(HasRecommendAlbumsVisibility));
        OnPropertyChanged(nameof(RecommendAlbumsCountText));
        OnPropertyChanged(nameof(ShowFallbackRecentTracksVisibility));
        OnPropertyChanged(nameof(HasHomeContentVisibility));
        OnPropertyChanged(nameof(EmptyHomeVisibility));
        OnPropertyChanged(nameof(EmptyHomeNeedPluginsVisibility));
        OnPropertyChanged(nameof(EmptyHomeOfflineVisibility));
        OnPropertyChanged(nameof(EmptyHomeOfflineTitle));
        OnPropertyChanged(nameof(EmptyHomeOfflineDesc));
        OnPropertyChanged(nameof(EmptyHomeBackAllVisibility));
        OnPropertyChanged(nameof(LoadingHomeVisibility));
    }

    private void NotifyCatalogStateChanged()
    {
        OnPropertyChanged(nameof(EnabledPlatforms));
        OnPropertyChanged(nameof(HasPlatformsVisibility));
        OnPropertyChanged(nameof(NoPlatformsVisibility));
        OnPropertyChanged(nameof(HasRepoFeedVisibility));
        OnPropertyChanged(nameof(NoRepoFeedVisibility));
        OnPropertyChanged(nameof(HasDownloadableRepoItemsVisibility));
        OnPropertyChanged(nameof(ShowDesktopClientBannerVisibility));
        OnPropertyChanged(nameof(EmptyHomeNeedPluginsVisibility));
        OnPropertyChanged(nameof(EmptyHomeOfflineVisibility));
        OnPropertyChanged(nameof(AccountPillLabel));
        OnPropertyChanged(nameof(ActiveAccountAvatarUrl));
        OnPropertyChanged(nameof(HasActiveAccountAvatarVisibility));
        OnPropertyChanged(nameof(NoActiveAccountAvatarVisibility));
        OnPropertyChanged(nameof(HomeHeaderTitle));
        OnPropertyChanged(nameof(HomePlatformSubtitle));
        OnPropertyChanged(nameof(SelectedSourceSelectorName));
        OnPropertyChanged(nameof(SelectedSourceSelectorBadge));
        OnPropertyChanged(nameof(SelectedSourceDotBrush));
        OnPropertyChanged(nameof(SelectedSourceDotVisibility));
        OnPropertyChanged(nameof(SelectedSourceAllGlyphVisibility));
        OnPropertyChanged(nameof(ShowPlaylistSyncHintVisibility));
        OnPropertyChanged(nameof(HasCloudLibraryLoginVisibility));
        OnPropertyChanged(nameof(PlaylistSyncHintTitle));
        OnPropertyChanged(nameof(PlaylistSyncHintDesc));
        OnPropertyChanged(nameof(PlaylistSyncHintButtonLabel));
    }

    public async Task RefreshPluginsAsync()
    {
        Plugins.Clear();
        foreach (var p in await _bridge.ListPluginsAsync()) Plugins.Add(p);
    }

    public async Task RefreshRecommendAsync()
    {
        var filter = SelectedPlatformId == "aggregate" ? null : SelectedPlatformId;
        var (tracks, playlists, albums) = await _bridge.FetchRecommendBundleAsync(filter);
        RecommendTracks.Clear();
        foreach (var t in tracks) RecommendTracks.Add(t);
        RecommendPlaylists.Clear();
        foreach (var p in playlists) RecommendPlaylists.Add(p);
        RecommendAlbums.Clear();
        foreach (var a in albums) RecommendAlbums.Add(a);
        RefreshCardPlayingStates();
        NotifyHomeContentChanged();
    }

    public async Task TogglePlatformAsync(PlatformAccountItem platform)
    {
        var next = !platform.Enabled;
        if (await _bridge.Auth.TogglePlatformAsync(platform.SourceId, next))
        {
            await RefreshPlatformAccountsAsync();
            if (!next && SelectedPlatformId == platform.SourceId)
            {
                SelectedPlatformId = "aggregate";
            }
            await RefreshRecommendAsync();
            StatusMessage = next ? $"已开启「{platform.Name}」" : $"已停用「{platform.Name}」";
        }
    }

    public async Task InstallPluginZipAsync(string zipPath)
    {
        var ok = await _bridge.InstallPluginZipAsync(zipPath);
        if (ok)
        {
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            StatusMessage = $"扩展已加载：{Path.GetFileName(zipPath)}";
            CatalogFeedback = StatusMessage;
        }
        else
        {
            CatalogFeedback = "加载扩展包失败，请检查文件格式";
            StatusMessage = CatalogFeedback;
        }
    }

    public async Task InstallLxScriptFileAsync(string filePath)
    {
        try
        {
            var code = await File.ReadAllTextAsync(filePath);
            if (string.IsNullOrWhiteSpace(code)) return;
            var ok = await _bridge.InstallLxScriptAsync(code, Path.GetFileName(filePath));
            if (ok)
            {
                await RefreshPluginsAsync();
                StatusMessage = $"已导入自定义音源脚本：{Path.GetFileName(filePath)}";
                CatalogFeedback = StatusMessage;
            }
            else
            {
                CatalogFeedback = "导入音源脚本失败，请检查脚本格式";
            }
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"读取脚本失败：{ex.Message}";
        }
    }

    public async Task InstallLxScriptAsync()
    {
        var code = LxScriptInput.Trim();
        if (string.IsNullOrEmpty(code)) return;
        var ok = await _bridge.InstallLxScriptAsync(code);
        if (ok)
        {
            LxScriptInput = string.Empty;
            StatusMessage = "已导入自定义音源脚本";
            CatalogFeedback = StatusMessage;
        }
        else
        {
            CatalogFeedback = "导入音源脚本失败";
        }
    }

    public string DesktopClientStatusText => DesktopAuthDetector.DetectRunningApps().SummaryText;

    public System.Windows.Media.Brush DesktopClientStatusDotBrush
    {
        get
        {
            var st = DesktopAuthDetector.DetectRunningApps();
            var c = (st.QqRunning || st.WeChatRunning)
                ? System.Windows.Media.Color.FromRgb(0x22, 0xC5, 0x5E)
                : System.Windows.Media.Color.FromRgb(0x94, 0xA3, 0xB8);
            var b = new System.Windows.Media.SolidColorBrush(c);
            b.Freeze();
            return b;
        }
    }

    public string LoggedInSummaryBadge
    {
        get
        {
            if (PlatformAccounts.Count == 0) return "尚未下载音乐平台插件";
            var logged = PlatformAccounts.Count(p => p.LoggedIn);
            var enabled = PlatformAccounts.Count(p => p.Enabled);
            return logged > 0
                ? $"已登录 {logged} / {enabled} 个音乐平台"
                : $"已安装 {enabled} 个平台插件 · 访客免登畅听";
        }
    }

    public async Task RefreshPlatformAccountsAsync()
    {
        // 先同步远端目录权重（如 Apple Music 置顶），再读取已安装平台列表确保首屏即为最新顺序
        var snap = await _bridge.Plugins.GetBootstrapAsync();
        PlatformAccounts.Clear();
        foreach (var item in await _bridge.Auth.GetAuthSummaryAsync())
        {
            PlatformAccounts.Add(item);
        }

        ApplyBootstrapSnapshot(snap);
        await RefreshCloudPlaylistsAsync();
        OnPropertyChanged(nameof(LoggedInSummaryBadge));
        OnPropertyChanged(nameof(DesktopClientStatusText));
        NotifyCatalogStateChanged();
    }

    private void ApplyBootstrapSnapshot(BridgePluginClient.BootstrapSnapshot snap)
    {
        CatalogConfigured = snap.Configured;
        DiscoveryMode = snap.DiscoveryMode;
        DisclaimerAccepted = snap.DisclaimerAccepted;
        if (!string.IsNullOrWhiteSpace(snap.RepoUrl))
        {
            RepoUrlInput = snap.RepoUrl;
        }
        else if (string.Equals(snap.DiscoveryMode, "community", StringComparison.OrdinalIgnoreCase))
        {
            RepoUrlInput = string.Empty;
        }
        CatalogName = string.IsNullOrWhiteSpace(snap.CatalogName) ? "社区扩展目录" : snap.CatalogName;
        RepoFeedItems.Clear();
        AvailableRepoItems.Clear();
        foreach (var item in snap.Platforms)
        {
            RepoFeedItems.Add(item);
            if (!item.Installed || item.UpdateAvailable)
            {
                AvailableRepoItems.Add(item);
            }
        }
        OnPropertyChanged(nameof(AllCatalogInstalledVisibility));
        OnPropertyChanged(nameof(AllCatalogInstalledSummary));
    }

    public async Task RefreshCatalogDiscoveryAsync()
    {
        try
        {
            var snap = await _bridge.Plugins.GetBootstrapAsync(refresh: true);
            ApplyBootstrapSnapshot(snap);
            NotifyCatalogStateChanged();
            CatalogFeedback = snap.Platforms.Count > 0
                ? $"已刷新「{CatalogName}」，发现 {snap.Platforms.Count} 个可下载扩展"
                : "暂未发现可用扩展，请检查网络或代理设置后重试";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"刷新目录失败：{ex.Message}";
        }
    }

    public async Task ResetToCommunityDiscoveryAsync()
    {
        try
        {
            var snap = await _bridge.Plugins.SetBootstrapConfigAsync(string.Empty, reset: true);
            ApplyBootstrapSnapshot(snap);
            NotifyCatalogStateChanged();
            CatalogFeedback = $"已恢复社区开放标签自动发现，共找到 {snap.Platforms.Count} 个扩展";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"恢复社区发现失败：{ex.Message}";
        }
    }

    public async Task FetchPluginRepoAsync()
    {
        var url = RepoUrlInput.Trim();
        if (string.IsNullOrWhiteSpace(url))
        {
            await ResetToCommunityDiscoveryAsync();
            return;
        }
        try
        {
            var snap = await _bridge.Plugins.SetBootstrapConfigAsync(url);
            ApplyBootstrapSnapshot(snap);
            NotifyCatalogStateChanged();
            CatalogFeedback = $"已切换自定义扩展源「{CatalogName}」，发现 {snap.Platforms.Count} 个扩展";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"连接自定义源失败：{ex.Message}";
        }
    }

    public async Task SyncPlatformLibraryAsync(PlatformAccountItem platform)
    {
        try
        {
            var (playlists, liked) = await _bridge.Auth.FetchLibraryAsync(platform.SourceId);
            MergeCloudPlaylists(platform.SourceId, playlists);
            var added = 0;
            foreach (var song in liked)
            {
                if (!LikedSongs.Any(x => x.SongKey == song.SongKey))
                {
                    LikedSongs.Insert(0, song);
                    added++;
                }
            }
            if (added > 0)
            {
                _library.SaveLikedSongs(LikedSongs);
                OnPropertyChanged(nameof(LikedCountLabel));
                OnPropertyChanged(nameof(LikedCountBadgeText));
            }
            StatusMessage = $"已同步「{platform.Name}」{playlists.Count} 个歌单与 {added} 首红心曲目";
        }
        catch (Exception ex)
        {
            StatusMessage = $"同步资料库失败：{ex.Message}";
        }
    }

    public async Task LogoutPlatformAsync(PlatformAccountItem platform)
    {
        await _bridge.Auth.LogoutAsync(platform.SourceId);
        await RefreshPlatformAccountsAsync();
        StatusMessage = $"已退出「{platform.Name}」账号";
    }

    public async Task SelectPlatformFilterAsync(string sourceId)
    {
        SelectedPlatformId = sourceId;
        ActivePage = "home";
        IsLoadingHome = true;
        try
        {
            await RefreshRecommendAsync();
        }
        finally
        {
            IsLoadingHome = false;
            NotifyHomeContentChanged();
        }
    }
}
