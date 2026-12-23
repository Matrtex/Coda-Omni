// Windows 原生异步高清专辑封面加载与 LRU 内存缓存辅助器：连接复用、按最久未使用温和淘汰与防盗链代理支持，避免 UI 线程阻塞。

using System.Collections.Concurrent;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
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
    private static readonly ConcurrentDictionary<string, Lazy<Task<BitmapImage?>>> InFlight = new(StringComparer.Ordinal);
    private static readonly ConcurrentDictionary<string, Lazy<Task<byte[]>>> Downloads = new(StringComparer.Ordinal);
    private const int MaxSourceBytes = 16 * 1024 * 1024;
    private const long MaxDecodedBytes = 80L * 1024 * 1024;
    private static readonly object BudgetLock = new();
    private static long _decodedBytes;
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

    /// 切歌加载新封面期间保留上一张有效封面，杜绝大屏主封面闪回占位底色或触发透明窗局部脏区灰块。
    public static readonly DependencyProperty KeepPreviousWhileLoadingProperty = DependencyProperty.RegisterAttached(
        "KeepPreviousWhileLoading",
        typeof(bool),
        typeof(ArtworkImageHelper),
        new PropertyMetadata(false));

    public static string? GetCoverUrl(DependencyObject obj) => (string?)obj.GetValue(CoverUrlProperty);
    public static void SetCoverUrl(DependencyObject obj, string? value) => obj.SetValue(CoverUrlProperty, value);

    public static int GetDecodeWidth(DependencyObject obj) => (int)obj.GetValue(DecodeWidthProperty);
    public static void SetDecodeWidth(DependencyObject obj, int value) => obj.SetValue(DecodeWidthProperty, value);

    public static bool GetKeepPreviousWhileLoading(DependencyObject obj) => (bool)obj.GetValue(KeepPreviousWhileLoadingProperty);
    public static void SetKeepPreviousWhileLoading(DependencyObject obj, bool value) => obj.SetValue(KeepPreviousWhileLoadingProperty, value);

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
            trimmed = $"https:{trimmed}";
        }
        if (trimmed.StartsWith("file:///", StringComparison.OrdinalIgnoreCase))
        {
            return trimmed;
        }
        if (trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
        {
            var bridge = BridgeBaseUrl.TrimEnd('/');
            if (trimmed.StartsWith(bridge + "/api/", StringComparison.OrdinalIgnoreCase)) return trimmed;
            return $"{bridge}/api/proxy/image?url={Uri.EscapeDataString(trimmed)}";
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
        static long Size(BitmapImage bm) => (long)bm.PixelWidth * bm.PixelHeight * 4;
        var bytes = Size(bitmap);
        if (bytes > MaxDecodedBytes) return;
        lock (BudgetLock)
        {
            if (Cache.ContainsKey(key)) return;
            if (Cache.Count >= MaxCacheEntries || _decodedBytes + bytes > MaxDecodedBytes)
            {
                foreach (var item in Cache.OrderBy(kv => kv.Value.LastAccessTick))
                {
                    if (Cache.TryRemove(item.Key, out var removed)) _decodedBytes -= Size(removed.Bitmap);
                    if (Cache.Count < MaxCacheEntries && _decodedBytes + bytes <= MaxDecodedBytes) break;
                }
            }
            Cache[key] = new CacheEntry { Bitmap = bitmap, LastAccessTick = Interlocked.Increment(ref _accessClock) };
            _decodedBytes += bytes;
        }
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

        var keepPrevious = GetKeepPreviousWhileLoading(img);
        if (!keepPrevious)
        {
            img.Source = null;
        }
        var bitmap = await FetchBitmapAsync(resolved, decodeWidth, cacheKey);
        if (string.Equals(GetCoverUrl(img), rawUrl, StringComparison.Ordinal))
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
        return InFlight.GetOrAdd(cacheKey, _ => new Lazy<Task<BitmapImage?>>(
            () => LoadCoreAsync(url, decodeWidth, cacheKey))).Value;
    }

    // 同一原图只下载一次。不同宽度共享传输任务，分别解码，原图缓存交给桥接层。
    private static async Task<byte[]> ReadSourceAsync(string url)
    {
        try
        {
            if (url.StartsWith("file:///", StringComparison.OrdinalIgnoreCase) && Uri.TryCreate(url, UriKind.Absolute, out var file))
            {
                if (new FileInfo(file.LocalPath).Length > MaxSourceBytes) return [];
                return await File.ReadAllBytesAsync(file.LocalPath).ConfigureAwait(false);
            }
            using var response = await Http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false);
            if (!response.IsSuccessStatusCode || response.Content.Headers.ContentLength > MaxSourceBytes) return [];
            using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            await response.Content.LoadIntoBufferAsync(MaxSourceBytes, deadline.Token).ConfigureAwait(false);
            return await response.Content.ReadAsByteArrayAsync(deadline.Token).ConfigureAwait(false);
        }
        finally
        {
            Downloads.TryRemove(url, out _);
        }
    }

    private static async Task<BitmapImage?> LoadCoreAsync(string url, int decodeWidth, string cacheKey)
    {
        try
        {
            var bytes = await Downloads.GetOrAdd(url, key => new Lazy<Task<byte[]>>(
                () => ReadSourceAsync(key))).Value.ConfigureAwait(false);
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
        var (_, lum) = await LoadStageBackdropAsync(rawUrl).ConfigureAwait(false);
        return lum;
    }

    /// 原子生成正在播放大屏的预模糊 GPU 光幕纹理与感知亮度，避免 AllowsTransparency+BitmapCache 局部脏区灰块闪烁。
    public static async Task<(BitmapSource? Bokeh, double Luminance)> LoadStageBackdropAsync(string? rawUrl)
    {
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved)) return (null, 0.16);
        var cacheKey = $"96|{resolved}";
        var bmp = TryGetCached(cacheKey, out var cached)
            ? cached
            : await FetchBitmapAsync(resolved, 96, cacheKey).ConfigureAwait(false);
        if (bmp is null) return (null, 0.16);
        return await Task.Run(() =>
        {
            var lum = AdaptiveContrast.EstimateBitmapLuminance(bmp, fallback: 0.16);
            var bokeh = BuildStageBokehBitmap(bmp);
            return ((BitmapSource?)bokeh, lum);
        }).ConfigureAwait(false);
    }

    /// 在后台线程用三遍可分离盒式模糊（等效大半径高斯）生成 128×96 冻结光幕位图，零 GPU BlurEffect 与 BitmapCache 开销。
    public static BitmapSource? BuildStageBokehBitmap(BitmapSource? source)
    {
        if (source is null || source.PixelWidth <= 0 || source.PixelHeight <= 0) return null;
        try
        {
            const int targetW = 128;
            const int targetH = 96;
            var scaled = new TransformedBitmap(
                source,
                new ScaleTransform(targetW / (double)source.PixelWidth, targetH / (double)source.PixelHeight));
            var fmt = new FormatConvertedBitmap(scaled, PixelFormats.Bgra32, null, 0);
            var w = fmt.PixelWidth;
            var h = fmt.PixelHeight;
            if (w <= 0 || h <= 0) return null;

            var stride = w * 4;
            var pixels = new byte[h * stride];
            fmt.CopyPixels(pixels, stride, 0);

            var r = new float[w * h];
            var g = new float[w * h];
            var b = new float[w * h];
            for (var i = 0; i < w * h; i++)
            {
                var p = i * 4;
                b[i] = pixels[p];
                g[i] = pixels[p + 1];
                r[i] = pixels[p + 2];
            }

            var tmp = new float[w * h];
            for (var pass = 0; pass < 3; pass++)
            {
                BoxBlurChannel(r, tmp, w, h, radius: 13);
                BoxBlurChannel(g, tmp, w, h, radius: 13);
                BoxBlurChannel(b, tmp, w, h, radius: 13);
            }

            for (var i = 0; i < w * h; i++)
            {
                // 温和提升 1.16x 色彩饱和度，还原 Apple Music 沉浸光幕的温润氛围层次
                var gray = 0.2126f * r[i] + 0.7152f * g[i] + 0.0722f * b[i];
                var sr = Math.Clamp(gray + (r[i] - gray) * 1.16f, 0f, 255f);
                var sg = Math.Clamp(gray + (g[i] - gray) * 1.16f, 0f, 255f);
                var sb = Math.Clamp(gray + (b[i] - gray) * 1.16f, 0f, 255f);
                var p = i * 4;
                pixels[p] = (byte)sb;
                pixels[p + 1] = (byte)sg;
                pixels[p + 2] = (byte)sr;
                pixels[p + 3] = 255;
            }

            var wb = BitmapSource.Create(w, h, 96, 96, PixelFormats.Bgra32, null, pixels, stride);
            wb.Freeze();
            return wb;
        }
        catch
        {
            return null;
        }
    }

    private static void BoxBlurChannel(float[] data, float[] temp, int w, int h, int radius)
    {
        var inv = 1f / (radius * 2 + 1);
        for (var y = 0; y < h; y++)
        {
            var row = y * w;
            float sum = 0f;
            for (var k = -radius; k <= radius; k++)
            {
                sum += data[row + Math.Clamp(k, 0, w - 1)];
            }
            for (var x = 0; x < w; x++)
            {
                temp[row + x] = sum * inv;
                var addIdx = Math.Clamp(x + radius + 1, 0, w - 1);
                var remIdx = Math.Clamp(x - radius, 0, w - 1);
                sum += data[row + addIdx] - data[row + remIdx];
            }
        }
        for (var x = 0; x < w; x++)
        {
            float sum = 0f;
            for (var k = -radius; k <= radius; k++)
            {
                sum += temp[Math.Clamp(k, 0, h - 1) * w + x];
            }
            for (var y = 0; y < h; y++)
            {
                data[y * w + x] = sum * inv;
                var addIdx = Math.Clamp(y + radius + 1, 0, h - 1);
                var remIdx = Math.Clamp(y - radius, 0, h - 1);
                sum += temp[addIdx * w + x] - temp[remIdx * w + x];
            }
        }
    }
}
