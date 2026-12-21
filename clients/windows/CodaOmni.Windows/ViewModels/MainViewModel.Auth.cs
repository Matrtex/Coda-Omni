// Windows 主视图模型平台与账号域：内置多平台管理、启停切换、扫码登录、歌单同步与折叠扩展实验室状态。

using System.Collections.ObjectModel;
using System.IO;
using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private string _repoUrlInput = string.Empty;
    private string _selectedPlatformId = "aggregate";
    private string _catalogName = string.Empty;
    private string _catalogFeedback = string.Empty;
    private bool _isLightTheme;
    private bool _showAdvancedExtensions;

    public ObservableCollection<PlatformAccountItem> PlatformAccounts { get; } = new();
    public ObservableCollection<PluginRepoPluginItem> RepoFeedItems { get; } = new();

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
                OnPropertyChanged(nameof(ClearPlatformFilterVisibility));
                OnPropertyChanged(nameof(ActiveAccountAvatarUrl));
                OnPropertyChanged(nameof(HasActiveAccountAvatarVisibility));
                OnPropertyChanged(nameof(NoActiveAccountAvatarVisibility));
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
        ? "收起扩展实验室 ▴"
        : "扩展实验室（导入自定义扩展 / 跨端同步）▾";

    public Visibility HasHomeContentVisibility =>
        (RecommendTracks.Count > 0 || LocalTracks.Count > 0) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility EmptyHomeVisibility =>
        (!IsLoadingHome && RecommendTracks.Count == 0 && LocalTracks.Count == 0) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasPlatformsVisibility => PlatformAccounts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility NoPlatformsVisibility => PlatformAccounts.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasRepoFeedVisibility => RepoFeedItems.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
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
        OnPropertyChanged(nameof(LoadingHomeVisibility));
    }

    private void NotifyCatalogStateChanged()
    {
        OnPropertyChanged(nameof(EnabledPlatforms));
        OnPropertyChanged(nameof(HasPlatformsVisibility));
        OnPropertyChanged(nameof(NoPlatformsVisibility));
        OnPropertyChanged(nameof(HasRepoFeedVisibility));
        OnPropertyChanged(nameof(AccountPillLabel));
        OnPropertyChanged(nameof(ActiveAccountAvatarUrl));
        OnPropertyChanged(nameof(HasActiveAccountAvatarVisibility));
        OnPropertyChanged(nameof(NoActiveAccountAvatarVisibility));
        OnPropertyChanged(nameof(HomeHeaderTitle));
        OnPropertyChanged(nameof(HomePlatformSubtitle));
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

    public async Task RefreshPlatformAccountsAsync()
    {
        PlatformAccounts.Clear();
        foreach (var item in await _bridge.Auth.GetAuthSummaryAsync())
        {
            PlatformAccounts.Add(item);
        }

        var (_, name, catalogItems) = await _bridge.Plugins.GetBootstrapAsync();
        CatalogName = string.IsNullOrWhiteSpace(name) ? "扩展目录" : name;
        RepoFeedItems.Clear();
        foreach (var item in catalogItems) RepoFeedItems.Add(item);
        await RefreshCloudPlaylistsAsync();
        NotifyCatalogStateChanged();
    }

    public async Task FetchPluginRepoAsync()
    {
        var url = RepoUrlInput.Trim();
        if (string.IsNullOrWhiteSpace(url)) return;
        try
        {
            var (_, name, items) = await _bridge.Plugins.SetBootstrapConfigAsync(url);
            CatalogName = string.IsNullOrWhiteSpace(name) ? "扩展目录" : name;
            RepoFeedItems.Clear();
            foreach (var item in items) RepoFeedItems.Add(item);
            RepoUrlInput = string.Empty;
            NotifyCatalogStateChanged();
            CatalogFeedback = $"已同步「{CatalogName}」共 {items.Count} 项";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"拉取目录失败：{ex.Message}";
        }
    }

    public async Task InstallSelectedRepoPluginsAsync()
    {
        var picked = RepoFeedItems.Where(x => x.Selected).Select(x => x.Id).ToList();
        if (picked.Count == 0) return;
        try
        {
            var count = await _bridge.Plugins.ConnectBootstrapPlatformsAsync(picked);
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            CatalogFeedback = $"已加载 {count} 项扩展";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"加载扩展失败：{ex.Message}";
        }
    }

    public async Task ConnectSingleCatalogPlatformAsync(PluginRepoPluginItem item)
    {
        try
        {
            await _bridge.Plugins.ConnectBootstrapPlatformsAsync(new[] { item.Id });
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"接入失败：{ex.Message}";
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

    /// 公开文档截图前仅对当前登录用户的个人身份信息（昵称、真实头像、含昵称歌单前缀）脱敏，保留 100% 真实曲目与封面。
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
                Name = p.Name,
                ShortName = p.ShortName,
                Description = p.Description,
                BrandColor = p.BrandColor,
                Glyph = p.Glyph,
                BuiltIn = p.BuiltIn,
                Enabled = p.Enabled,
                Supported = p.Supported,
                LoggedIn = true,
                SupportsQr = p.SupportsQr,
                SupportsSms = p.SupportsSms,
                SupportsCookie = p.SupportsCookie,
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
                if (name.StartsWith("喜欢的音乐", StringComparison.Ordinal))
                {
                    name = "我" + name;
                }
                else if (name.StartsWith("的", StringComparison.Ordinal) && name.Length > 1)
                {
                    name = name[1..].Trim();
                }
                pl.Name = string.IsNullOrWhiteSpace(name) ? "精选私藏歌单" : name;

                if (!string.IsNullOrWhiteSpace(pl.Copywriter))
                {
                    var cw = pl.Copywriter;
                    foreach (var nick in realNicks)
                    {
                        cw = cw.Replace(nick, "Coda 听友", StringComparison.OrdinalIgnoreCase);
                    }
                    pl.Copywriter = cw;
                }
            }
        }

        ScrubPlaylists(_cloudPlaylists);
        ScrubPlaylists(_localPlaylists);
        ScrubPlaylists(RecommendPlaylists);
        RebuildUserPlaylists();
        NotifyCatalogStateChanged();
        NotifyHomeContentChanged();
    }
}
