// Windows 原生异步高清专辑封面加载与 LRU 内存缓存辅助器：连接复用、按最久未使用温和淘汰与防盗链代理支持，避免 UI 线程阻塞。

using System.Collections.Concurrent;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;

namespace CodaOmni.Windows.Services;

public static class ArtworkImageHelper
{
    private sealed class CacheEntry
    {
        public required BitmapImage Bitmap { get; init; }
        public long LastAccessTick;
    }

    private const int MaxCacheEntries = 280;
    private static readonly HttpClient Http = CreateClient();
    private static readonly ConcurrentDictionary<string, CacheEntry> Cache = new(StringComparer.Ordinal);
    private static readonly ConcurrentDictionary<string, Task<BitmapImage?>> InFlight = new(StringComparer.Ordinal);
    private static long _accessClock;

    public static string BridgeBaseUrl { get; set; } = "http://127.0.0.1:4318";

    public static readonly DependencyProperty CoverUrlProperty = DependencyProperty.RegisterAttached(
        "CoverUrl",
        typeof(string),
        typeof(ArtworkImageHelper),
        new PropertyMetadata(null, OnCoverUrlChanged));

    public static readonly DependencyProperty DecodeWidthProperty = DependencyProperty.RegisterAttached(
        "DecodeWidth",
        typeof(int),
        typeof(ArtworkImageHelper),
        new PropertyMetadata(320));

    public static string? GetCoverUrl(DependencyObject obj) => (string?)obj.GetValue(CoverUrlProperty);
    public static void SetCoverUrl(DependencyObject obj, string? value) => obj.SetValue(CoverUrlProperty, value);

    public static int GetDecodeWidth(DependencyObject obj) => (int)obj.GetValue(DecodeWidthProperty);
    public static void SetDecodeWidth(DependencyObject obj, int value) => obj.SetValue(DecodeWidthProperty, value);

    private static HttpClient CreateClient()
    {
        var handler = new SocketsHttpHandler
        {
            PooledConnectionLifetime = TimeSpan.FromMinutes(5),
            PooledConnectionIdleTimeout = TimeSpan.FromMinutes(2),
            MaxConnectionsPerServer = 16,
            AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate | DecompressionMethods.Brotli,
        };
        var client = new HttpClient(handler) { Timeout = TimeSpan.FromSeconds(10) };
        client.DefaultRequestHeaders.TryAddWithoutValidation(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36");
        return client;
    }

    private static string? ResolveImageUrl(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var trimmed = raw.Trim();
        if (trimmed.StartsWith("/api/", StringComparison.OrdinalIgnoreCase))
        {
            return $"{BridgeBaseUrl.TrimEnd('/')}{trimmed}";
        }
        if (trimmed.StartsWith("//", StringComparison.Ordinal))
        {
            return $"https:{trimmed}";
        }
        if (trimmed.StartsWith("file:///", StringComparison.OrdinalIgnoreCase))
        {
            return trimmed;
        }
        if (trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
        {
            return trimmed;
        }
        return null;
    }

    private static bool TryGetCached(string key, out BitmapImage bitmap)
    {
        if (Cache.TryGetValue(key, out var entry))
        {
            entry.LastAccessTick = Interlocked.Increment(ref _accessClock);
            bitmap = entry.Bitmap;
            return true;
        }
        bitmap = null!;
        return false;
    }

    private static void PutCached(string key, BitmapImage bitmap)
    {
        if (Cache.Count >= MaxCacheEntries)
        {
            var evictCount = MaxCacheEntries / 3;
            var oldestKeys = Cache
                .OrderBy(kv => kv.Value.LastAccessTick)
                .Take(evictCount)
                .Select(kv => kv.Key)
                .ToList();
            foreach (var oldKey in oldestKeys)
            {
                Cache.TryRemove(oldKey, out _);
            }
        }
        Cache[key] = new CacheEntry
        {
            Bitmap = bitmap,
            LastAccessTick = Interlocked.Increment(ref _accessClock),
        };
    }

    private static async void OnCoverUrlChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not Image img) return;
        var rawUrl = e.NewValue as string;
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved))
        {
            img.Source = null;
            return;
        }

        var decodeWidth = Math.Clamp(GetDecodeWidth(img), 64, 720);
        var cacheKey = $"{decodeWidth}|{resolved}";
        if (TryGetCached(cacheKey, out var cached))
        {
            img.Source = cached;
            return;
        }

        img.Source = null;
        var bitmap = await FetchBitmapAsync(resolved, decodeWidth, cacheKey);
        if (bitmap is not null && string.Equals(GetCoverUrl(img), rawUrl, StringComparison.Ordinal))
        {
            img.Source = bitmap;
        }
    }

    /// 供 3D 封面流与自绘视觉元素异步加载并复用共享封面内存缓存。
    public static Task<BitmapImage?> LoadBitmapAsync(string? rawUrl, int decodeWidth = 320)
    {
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved)) return Task.FromResult<BitmapImage?>(null);
        var width = Math.Clamp(decodeWidth, 64, 720);
        var cacheKey = $"{width}|{resolved}";
        if (TryGetCached(cacheKey, out var cached)) return Task.FromResult<BitmapImage?>(cached);
        return FetchBitmapAsync(resolved, width, cacheKey);
    }

    private static Task<BitmapImage?> FetchBitmapAsync(string url, int decodeWidth, string cacheKey)
    {
        return InFlight.GetOrAdd(cacheKey, _ => LoadCoreAsync(url, decodeWidth, cacheKey));
    }

    private static async Task<BitmapImage?> LoadCoreAsync(string url, int decodeWidth, string cacheKey)
    {
        try
        {
            byte[] bytes;
            if (url.StartsWith("file:///", StringComparison.OrdinalIgnoreCase) && Uri.TryCreate(url, UriKind.Absolute, out var fileUri))
            {
                if (!File.Exists(fileUri.LocalPath)) return null;
                bytes = await File.ReadAllBytesAsync(fileUri.LocalPath).ConfigureAwait(false);
            }
            else
            {
                using var resp = await Http.GetAsync(url).ConfigureAwait(false);
                if (!resp.IsSuccessStatusCode) return null;
                bytes = await resp.Content.ReadAsByteArrayAsync().ConfigureAwait(false);
            }
            if (bytes.Length < 64) return null;

            using var ms = new MemoryStream(bytes);
            var bmp = new BitmapImage();
            bmp.BeginInit();
            bmp.CacheOption = BitmapCacheOption.OnLoad;
            bmp.DecodePixelWidth = decodeWidth;
            bmp.StreamSource = ms;
            bmp.EndInit();
            bmp.Freeze();

            PutCached(cacheKey, bmp);
            return bmp;
        }
        catch
        {
            return null;
        }
        finally
        {
            InFlight.TryRemove(cacheKey, out _);
        }
    }

    /// 异步计算专辑封面全画幅综合感知亮度（0=极暗，1=极亮），由统一 AdaptiveContrast 组件驱动前景文字动态微调。
    public static async Task<double> EstimateStageLuminanceAsync(string? rawUrl)
    {
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved)) return 0.16;
        var cacheKey = $"64|{resolved}";
        var bmp = TryGetCached(cacheKey, out var cached)
            ? cached
            : await FetchBitmapAsync(resolved, 64, cacheKey).ConfigureAwait(false);
        return AdaptiveContrast.EstimateBitmapLuminance(bmp, fallback: 0.16);
    }
}
