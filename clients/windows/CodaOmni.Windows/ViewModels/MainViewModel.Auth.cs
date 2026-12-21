// Windows 主视图模型平台与插件域：负责平台账号管理、云端目录接入、插件安装、空态引导显隐与深浅主题状态。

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
    private bool _isLightTheme;
    private bool _showAdvancedExtensions;

    public ObservableCollection<PlatformAccountItem> PlatformAccounts { get; } = new();
    public ObservableCollection<PluginRepoPluginItem> RepoFeedItems { get; } = new();

    public string RepoUrlInput
    {
        get => _repoUrlInput;
        set => SetField(ref _repoUrlInput, value);
    }

    public string SelectedPlatformId
    {
        get => _selectedPlatformId;
        set => SetField(ref _selectedPlatformId, value);
    }

    public bool IsLightTheme
    {
        get => _isLightTheme;
        set
        {
            if (SetField(ref _isLightTheme, value)) OnPropertyChanged(nameof(ThemeToggleLabel));
        }
    }

    public string ThemeToggleLabel => IsLightTheme ? "深色" : "浅色";

    public string CatalogName
    {
        get => _catalogName;
        set => SetField(ref _catalogName, value);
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
        ? "收起高级扩展与手动配置 ▴"
        : "高级扩展与手动配置（本地插件包 / 洛雪脚本 / 桥接设置）▾";

    public Visibility HasHomeContentVisibility =>
        (RecommendTracks.Count > 0 || LocalTracks.Count > 0) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility EmptyHomeVisibility =>
        (RecommendTracks.Count == 0 && LocalTracks.Count == 0) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasPlatformsVisibility => PlatformAccounts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasRepoFeedVisibility => RepoFeedItems.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility NeedCatalogInputVisibility => RepoFeedItems.Count == 0 ? Visibility.Visible : Visibility.Collapsed;

    public void NotifyHomeContentChanged()
    {
        OnPropertyChanged(nameof(FeaturedTracks));
        OnPropertyChanged(nameof(RecentAlbumTracks));
        OnPropertyChanged(nameof(HasHomeContentVisibility));
        OnPropertyChanged(nameof(EmptyHomeVisibility));
    }

    public async Task RefreshPluginsAsync()
    {
        Plugins.Clear();
        foreach (var p in await _bridge.ListPluginsAsync()) Plugins.Add(p);
    }

    public async Task RefreshRecommendAsync()
    {
        RecommendTracks.Clear();
        foreach (var t in await _bridge.FetchRecommendAsync()) RecommendTracks.Add(t);
        NotifyHomeContentChanged();
    }

    public async Task InstallPluginZipAsync(string zipPath)
    {
        var ok = await _bridge.InstallPluginZipAsync(zipPath);
        if (ok)
        {
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            NotifyHomeContentChanged();
            StatusMessage = $"平台插件接入成功：{Path.GetFileName(zipPath)}（访客音源已就绪）";
        }
        else
        {
            StatusMessage = "插件安装失败，请检查 .codaplugin/.qplug 文件与 Bridge 服务状态";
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
            StatusMessage = "已成功导入洛雪自定义音源脚本";
        }
        else
        {
            StatusMessage = "导入洛雪音源脚本失败，请检查 Bridge 连接状态";
        }
    }

    public async Task RefreshPlatformAccountsAsync()
    {
        PlatformAccounts.Clear();
        foreach (var item in await _bridge.Auth.GetAuthSummaryAsync())
        {
            PlatformAccounts.Add(item);
        }
        OnPropertyChanged(nameof(HasPlatformsVisibility));

        var (_, name, catalogItems) = await _bridge.Plugins.GetBootstrapAsync();
        CatalogName = string.IsNullOrWhiteSpace(name) ? "云端音乐平台" : name;
        RepoFeedItems.Clear();
        foreach (var item in catalogItems) RepoFeedItems.Add(item);
        OnPropertyChanged(nameof(HasRepoFeedVisibility));
        OnPropertyChanged(nameof(NeedCatalogInputVisibility));
    }

    public async Task FetchPluginRepoAsync()
    {
        var url = RepoUrlInput.Trim();
        if (string.IsNullOrWhiteSpace(url)) return;
        try
        {
            StatusMessage = "正在同步云端音乐平台目录…";
            var (_, name, items) = await _bridge.Plugins.SetBootstrapConfigAsync(url);
            CatalogName = string.IsNullOrWhiteSpace(name) ? "云端音乐平台" : name;
            RepoFeedItems.Clear();
            foreach (var item in items) RepoFeedItems.Add(item);
            RepoUrlInput = string.Empty;
            OnPropertyChanged(nameof(HasRepoFeedVisibility));
            OnPropertyChanged(nameof(NeedCatalogInputVisibility));
            StatusMessage = $"已同步「{CatalogName}」共 {items.Count} 个平台，勾选即可免登录听歌";
        }
        catch (Exception ex)
        {
            StatusMessage = $"拉取平台列表失败：{ex.Message}";
        }
    }

    public async Task InstallSelectedRepoPluginsAsync()
    {
        var picked = RepoFeedItems.Where(x => x.Selected).Select(x => x.Id).ToList();
        if (picked.Count == 0) return;
        try
        {
            StatusMessage = $"正在一键接入所选 {picked.Count} 个音乐平台…";
            var count = await _bridge.Plugins.ConnectBootstrapPlatformsAsync(picked);
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            NotifyHomeContentChanged();
            StatusMessage = $"已接入 {count} 个音乐平台，访客音源已就绪";
        }
        catch (Exception ex)
        {
            StatusMessage = $"接入平台失败：{ex.Message}";
        }
    }

    public async Task ConnectSingleCatalogPlatformAsync(PluginRepoPluginItem item)
    {
        try
        {
            StatusMessage = $"正在接入「{item.Name}」…";
            await _bridge.Plugins.ConnectBootstrapPlatformsAsync(new[] { item.Id });
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            NotifyHomeContentChanged();
            StatusMessage = $"已接入「{item.Name}」，免登录即可收听访客音源";
        }
        catch (Exception ex)
        {
            StatusMessage = $"接入「{item.Name}」失败：{ex.Message}";
        }
    }

    public async Task SyncPlatformLibraryAsync(PlatformAccountItem platform)
    {
        try
        {
            var liked = await _bridge.Auth.FetchLibraryLikedSongsAsync(platform.SourceId);
            var added = 0;
            foreach (var song in liked)
            {
                if (!LikedSongs.Any(x => x.SongKey == song.SongKey))
                {
                    LikedSongs.Insert(0, song);
                    added++;
                }
            }
            if (added > 0) _library.SaveLikedSongs(LikedSongs);
            StatusMessage = $"已同步「{platform.Name}」资料库：新增我喜欢的音乐 {added} 首";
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
        StatusMessage = $"已退出「{platform.Name}」账号，已切换为访客音源模式";
    }

    public async Task SelectPlatformFilterAsync(string sourceId)
    {
        SelectedPlatformId = sourceId;
        ActivePage = "home";
        RecommendTracks.Clear();
        var list = await _bridge.FetchRecommendAsync(sourceId == "aggregate" ? null : sourceId);
        foreach (var t in list) RecommendTracks.Add(t);
        NotifyHomeContentChanged();
        StatusMessage = sourceId == "aggregate"
            ? "已切换至全部已接入平台聚合推荐"
            : $"已切换至平台：{PlatformAccounts.FirstOrDefault(p => p.SourceId == sourceId)?.Name ?? sourceId}";
    }
}
