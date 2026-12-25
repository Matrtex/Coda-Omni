// Windows 3D Cover Flow 封面与倒影材质缓存部分类：按需异步构建、容量上限淘汰与离屏显存释放。

using System.Windows.Media;
using System.Windows.Media.Media3D;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Pages;

public partial class CoverFlowPageView
{
    private static DiffuseMaterial CreateFrozenTransparentMaterial()
    {
        var m = new DiffuseMaterial(Brushes.Transparent);
        m.Freeze();
        return m;
    }

    /// 切离 Cover Flow 或窗口隐藏时立即清空 3D 预烘焙封面/倒影纹理缓存，释放 RenderTargetBitmap 显存。
    internal void ReleaseOffscreenMaterials()
    {
        _materialCache.Clear();
        _loadingUrls.Clear();
        _lastOrderedCenterIdx = int.MinValue;
        foreach (var slot in _slots)
        {
            slot.BoundItemIndex = -1;
            slot.LoadedCoverUrl = null;
            slot.CoverModel.Material = TransparentMaterial;
            slot.ReflectionModel.Material = TransparentMaterial;
        }
    }

    private void BindSlotArtwork(CoverSlot3D slot, CoverCardItem item, int itemIdx)
    {
        slot.LoadedCoverUrl = item.CoverUrl;
        if (!string.IsNullOrWhiteSpace(item.CoverUrl))
        {
            if (_materialCache.TryGetValue(item.CoverUrl, out var cached))
            {
                ApplySlotMaterials(slot, cached);
                return;
            }
            if (ArtworkImageHelper.TryGetCachedBitmap(item.CoverUrl, CoverFlowTextureBuilder.TextureSize) is { } bmp)
            {
                var pair = CoverFlowTextureBuilder.BuildMaterialPair(bmp);
                _materialCache[item.CoverUrl] = pair;
                ApplySlotMaterials(slot, pair);
                return;
            }
        }

        ApplySlotMaterials(slot, CoverFlowTextureBuilder.GetFallbackMaterialPair(itemIdx, Vm?.IsLightTheme == true));
        if (!string.IsNullOrWhiteSpace(item.CoverUrl))
        {
            _ = EnsureMaterialLoadedAsync(item.CoverUrl, itemIdx);
        }
    }

    private void RefreshFallbackSlotMaterials()
    {
        var isLight = Vm?.IsLightTheme == true;
        foreach (var slot in _slots)
        {
            if (slot.BoundItemIndex < 0) continue;
            if (!string.IsNullOrWhiteSpace(slot.LoadedCoverUrl) && _materialCache.ContainsKey(slot.LoadedCoverUrl)) continue;
            ApplySlotMaterials(slot, CoverFlowTextureBuilder.GetFallbackMaterialPair(slot.BoundItemIndex, isLight));
        }
    }

    private void PrewarmNeighbors(int centerIndex)
    {
        var start = Math.Max(0, centerIndex - VisibleRadius - 2);
        var end = Math.Min(_items.Count - 1, centerIndex + VisibleRadius + 2);
        for (var i = start; i <= end; i++)
        {
            var url = _items[i].CoverUrl;
            if (!string.IsNullOrWhiteSpace(url) && !_materialCache.ContainsKey(url))
            {
                _ = EnsureMaterialLoadedAsync(url, i);
            }
        }
    }

    private async Task EnsureMaterialLoadedAsync(string url, int itemIdx)
    {
        if (_materialCache.ContainsKey(url) || !_loadingUrls.Add(url)) return;
        try
        {
            var bmp = await ArtworkImageHelper.LoadBitmapAsync(url, CoverFlowTextureBuilder.TextureSize);
            if (bmp is null) return;
            await Dispatcher.InvokeAsync(() =>
            {
                if (!IsVisible) return;
                if (_materialCache.Count >= MaxMaterialCacheEntries)
                {
                    var keep = _slots
                        .Select(s => s.LoadedCoverUrl)
                        .Where(u => !string.IsNullOrWhiteSpace(u))
                        .ToHashSet(StringComparer.OrdinalIgnoreCase);
                    foreach (var k in _materialCache.Keys.Where(k => !keep.Contains(k)).ToList())
                    {
                        _materialCache.Remove(k);
                    }
                }
                var pair = CoverFlowTextureBuilder.BuildMaterialPair(bmp);
                _materialCache[url] = pair;
                foreach (var slot in _slots)
                {
                    if (slot.BoundItemIndex >= 0 && string.Equals(slot.LoadedCoverUrl, url, StringComparison.Ordinal))
                    {
                        ApplySlotMaterials(slot, pair);
                    }
                }
            }, DispatcherPriority.Background);
        }
        finally
        {
            _loadingUrls.Remove(url);
        }
    }

    private static void ApplySlotMaterials(CoverSlot3D slot, CoverMaterialPair pair)
    {
        slot.CoverModel.Material = pair.CoverMaterial;
        slot.ReflectionModel.Material = pair.ReflectionMaterial;
    }
}
