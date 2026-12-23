// Windows 主视图模型插件中心与脱敏分部：处理按需点击下载、批量更新、插件卸载与截图脱敏。

using System.Windows;
using CodaOmni.Windows.Models;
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

    public async Task DownloadAllPendingRepoPluginsAsync()
    {
        var pending = RepoFeedItems.Where(x => !x.Installed || x.UpdateAvailable).ToList();
        if (pending.Count == 0) return;
        if (!ConfirmCommunityDisclaimerIfNeeded()) return;
        foreach (var p in pending) p.IsDownloading = true;
        try
        {
            var hasUpdate = pending.Any(x => x.UpdateAvailable);
            var count = await _bridge.Plugins.ConnectBootstrapPlatformsAsync(
                pending.Select(x => x.Id),
                force: hasUpdate,
                acceptDisclaimer: true
            );
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
            CatalogFeedback = $"已完成 {count} 个音乐平台插件的本地沙盒安装";
            StatusMessage = CatalogFeedback;
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"批量下载失败：{ex.Message}";
        }
        finally
        {
            foreach (var p in pending) p.IsDownloading = false;
        }
    }

    public async Task InstallSelectedRepoPluginsAsync()
    {
        var picked = RepoFeedItems.Where(x => x.Selected).Select(x => x.Id).ToList();
        if (picked.Count == 0) return;
        if (!ConfirmCommunityDisclaimerIfNeeded()) return;
        try
        {
            var count = await _bridge.Plugins.ConnectBootstrapPlatformsAsync(picked, acceptDisclaimer: true);
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            CatalogFeedback = $"已下载并加载 {count} 项扩展";
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"加载扩展失败：{ex.Message}";
        }
    }

    public async Task ConnectSingleCatalogPlatformAsync(PluginRepoPluginItem item)
    {
        if (item.IsDownloading) return;
        if (!ConfirmCommunityDisclaimerIfNeeded()) return;
        item.IsDownloading = true;
        try
        {
            await _bridge.Plugins.ConnectBootstrapPlatformsAsync(
                new[] { item.Id },
                force: item.UpdateAvailable,
                acceptDisclaimer: true
            );
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
            CatalogFeedback = $"「{item.Name}」已下载并在本地沙盒激活，完整功能已就绪";
            StatusMessage = CatalogFeedback;
        }
        catch (Exception ex)
        {
            CatalogFeedback = $"下载「{item.Name}」失败：{ex.Message}";
        }
        finally
        {
            item.IsDownloading = false;
        }
    }

    public async Task UninstallPlatformAsync(PlatformAccountItem platform)
    {
        if (await _bridge.UninstallPluginAsync(platform.EffectivePluginId))
        {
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
