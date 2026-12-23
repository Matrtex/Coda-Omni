// 按平台隔离热搜与随机探索请求，切换时立即取消旧查询并忽略迟到结果。

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private CancellationTokenSource _discoveryScope = new();
    private int _discoveryVersion;
    private bool _isLoadingSearchDiscovery;

    public string SearchPlatformId
    {
        get => _searchPlatformId;
        set
        {
            if (!SetField(ref _searchPlatformId, value)) return;
            CancelActiveSearch();
            var previous = _discoveryScope;
            _discoveryScope = new CancellationTokenSource();
            previous.Cancel();
            previous.Dispose();
            HotSearchKeywords.Clear();
            SearchDiscoveryTopic = string.Empty;
            NotifyDiscoverHeaderChanged();
        }
    }

    /// 拉取指定平台实时热搜词（带 3 分钟内存缓存避免页面切换/换一批反复等待）；离线时退回本地/推荐曲目提取的随机候选词。
    public async Task RefreshHotSearchKeywordsAsync(string? sourceId = null, bool forceNetwork = false)
    {
        var sid = string.IsNullOrWhiteSpace(sourceId) ? SearchPlatformId : sourceId;
        var cacheKey = string.IsNullOrWhiteSpace(sid) ? "aggregate" : sid.Trim();
        if (!string.Equals(cacheKey, SearchPlatformId, StringComparison.OrdinalIgnoreCase)) return;
        var scope = _discoveryScope.Token;
        List<string> fetched;
        if (!forceNetwork &&
            _hotKeywordsCache.TryGetValue(cacheKey, out var cached) &&
            cached.ExpiresAt > DateTimeOffset.UtcNow &&
            cached.Keywords.Count > 0)
        {
            fetched = cached.Keywords.ToList();
            ShuffleList(fetched);
        }
        else
        {
            try
            {
                fetched = BridgeOnline ? await _bridge.Media.FetchHotSearchKeywordsAsync(cacheKey, scope) : [];
            }
            catch (Exception ex) when (IsRefreshFailure(ex))
            {
                fetched = [];
            }
            if (scope.IsCancellationRequested) return;
            if (fetched.Count > 0)
            {
                _hotKeywordsCache[cacheKey] = (DateTimeOffset.UtcNow.AddMinutes(3), fetched.ToList());
            }
        }
        if (fetched.Count == 0)
        {
            var pool = RecommendTracks.Concat(LocalTracks).Take(128)
                .SelectMany(s => new[] { s.PrimaryArtistName, s.Title })
                .Select(s => s?.Trim() ?? string.Empty)
                .Where(s => !string.IsNullOrEmpty(s) && s != "未知歌手" && s.Length <= 14)
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .ToList();
            ShuffleList(pool);
            fetched = pool.Take(16).ToList();
        }
        if (fetched.Count > 0)
        {
            ReconcileRows(HotSearchKeywords, fetched);
        }
        OnPropertyChanged(nameof(HasHotSearchKeywordsVisibility));
        OnPropertyChanged(nameof(HasSearchHubHotKeywordsVisibility));
    }

    /// 新发现页未输入关键词时，从平台实时热搜随机抽取主题拉取单曲/歌手/专辑，杜绝固定死数据或空屏。
    public async Task LoadRandomSearchDiscoveryAsync(bool forceRefresh = false)
    {
        if (IsShowingSearchResults || !string.IsNullOrWhiteSpace(SearchKeyword)) return;
        if (!forceRefresh && SearchResults.Count > 0 && !string.IsNullOrWhiteSpace(SearchDiscoveryTopic)) return;
        if (_isLoadingSearchDiscovery) return;
        var version = ++_discoveryVersion;
        _isLoadingSearchDiscovery = true;
        try
        {
            if (HotSearchKeywords.Count == 0)
            {
                await RefreshHotSearchKeywordsAsync(SearchPlatformId);
            }
            if (version != _discoveryVersion || IsShowingSearchResults || !string.IsNullOrWhiteSpace(SearchKeyword)) return;
            var candidates = HotSearchKeywords
                .Where(k => !string.IsNullOrWhiteSpace(k) && !string.Equals(k, _searchDiscoveryTopic, StringComparison.OrdinalIgnoreCase))
                .ToList();
            if (candidates.Count == 0) candidates = HotSearchKeywords.ToList();
            if (candidates.Count == 0) return;

            var picked = candidates[Random.Shared.Next(candidates.Count)];
            if (!BridgeOnline) SearchDiscoveryTopic = picked;
            await ExecuteSearchQueryAsync(picked, includeLocalMatches: false, shuffleResults: true);
        }
        finally
        {
            if (version == _discoveryVersion) _isLoadingSearchDiscovery = false;
        }
    }
}
