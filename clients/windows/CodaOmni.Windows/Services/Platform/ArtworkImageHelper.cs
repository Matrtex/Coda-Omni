// Windows 原生异步高清专辑封面加载与 LRU 内存缓存辅助器：连接复用、按最久未使用温和淘汰与防盗链代理支持，避免 UI 线程阻塞。

using System.Buffers;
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
        public required BitmapSource Bitmap { get; init; }
        public long LastAccessTick;
    }

    private sealed class InFlightDownload
    {
        public required Task<(byte[]? Buffer, int Length, bool Pooled)> Task { get; init; }
        public int Waiters;
    }

    private const int MaxCacheEntries = 140;
    private static readonly HttpClient Http = CreateClient();
    private static readonly ConcurrentDictionary<string, CacheEntry> Cache = new(StringComparer.Ordinal);
    private static readonly ConcurrentDictionary<string, Lazy<Task<BitmapSource?>>> InFlight = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, InFlightDownload> Downloads = new(StringComparer.Ordinal);
    private static readonly object DownloadsLock = new();
    private const int MaxSourceBytes = 16 * 1024 * 1024;
    private const int MaxPooledBufferBytes = 2 * 1024 * 1024;
    private const long MaxDecodedBytes = 36L * 1024 * 1024;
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
        if (trimmed.StartsWith("data:image/", StringComparison.OrdinalIgnoreCase))
        {
            return trimmed;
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

    /// 规范化解码宽度分档：合并相近卡片/封面尺寸避免同图多份重复解码，同时高于 150%+ DPI 物理像素零画质损失。
    public static int NormalizeDecodeWidth(int requested)
    {
        var clamped = Math.Clamp(requested, 64, 720);
        if (clamped <= 64) return 64;
        if (clamped <= 96) return 96;
        if (clamped <= 128) return 128;
        if (clamped <= 360) return 320;
        if (clamped <= 440) return 400;
        return 640;
    }

    /// 按 LRU 主动裁剪封面缓存，供后台/托盘休眠或切离重型页面时释放非托管 WIC 内存。
    public static void TrimCache(int maxKeepEntries = 24)
    {
        var keep = Math.Max(0, maxKeepEntries);
        lock (BudgetLock)
        {
            if (Cache.Count <= keep) return;
            foreach (var item in Cache.OrderBy(kv => kv.Value.LastAccessTick))
            {
                if (Cache.Count <= keep) break;
                if (Cache.TryRemove(item.Key, out var removed))
                {
                    _decodedBytes = Math.Max(0, _decodedBytes - EstimateDecodedBytes(removed.Bitmap));
                }
            }
        }
    }

    private static long EstimateDecodedBytes(BitmapSource bm) =>
        (long)bm.PixelWidth * bm.PixelHeight * Math.Max(1, (bm.Format.BitsPerPixel + 7) / 8);

    /// 同步读取内存缓存中的封面位图（不触发网络请求），供 3D 封面流首帧直出真实纹理避免占位闪烁。
    public static BitmapSource? TryGetCachedBitmap(string? rawUrl, int decodeWidth = 384)
    {
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved)) return null;
        var norm = NormalizeDecodeWidth(decodeWidth);
        if (TryGetCached($"{norm}|{resolved}", out var exact)) return exact;
        foreach (var candidate in new[] { 400, 320, 640 })
        {
            if (candidate != norm && TryGetCached($"{candidate}|{resolved}", out var fallback)) return fallback;
        }
        return null;
    }

    private static bool TryGetCached(string key, out BitmapSource bitmap)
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

    private static void PutCached(string key, BitmapSource bitmap)
    {
        var bytes = EstimateDecodedBytes(bitmap);
        if (bytes > MaxDecodedBytes) return;
        lock (BudgetLock)
        {
            if (Cache.ContainsKey(key)) return;
            if (Cache.Count >= MaxCacheEntries || _decodedBytes + bytes > MaxDecodedBytes)
            {
                foreach (var item in Cache.OrderBy(kv => kv.Value.LastAccessTick))
                {
                    if (Cache.TryRemove(item.Key, out var removed))
                    {
                        _decodedBytes = Math.Max(0, _decodedBytes - EstimateDecodedBytes(removed.Bitmap));
                    }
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

        var decodeWidth = NormalizeDecodeWidth(GetDecodeWidth(img));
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
    public static Task<BitmapSource?> LoadBitmapAsync(string? rawUrl, int decodeWidth = 320)
    {
        var resolved = ResolveImageUrl(rawUrl);
        if (string.IsNullOrEmpty(resolved)) return Task.FromResult<BitmapSource?>(null);
        var width = NormalizeDecodeWidth(decodeWidth);
        var cacheKey = $"{width}|{resolved}";
        if (TryGetCached(cacheKey, out var cached)) return Task.FromResult<BitmapSource?>(cached);
        return FetchBitmapAsync(resolved, width, cacheKey);
    }

    private static Task<BitmapSource?> FetchBitmapAsync(string url, int decodeWidth, string cacheKey)
    {
        return InFlight.GetOrAdd(cacheKey, _ => new Lazy<Task<BitmapSource?>>(
            () => LoadCoreAsync(url, decodeWidth, cacheKey))).Value;
    }

    // 使用 ArrayPool 流式读取原图并立即拷贝像素生成独立冻结 BitmapSource：彻底消除 BitmapImage 强引用 MemoryStream 与 LOH byte[] 碎片。
    private static async Task<(byte[]? Buffer, int Length, bool Pooled)> ReadSourcePooledAsync(string url)
    {
        if (url.StartsWith("data:image/", StringComparison.OrdinalIgnoreCase))
        {
            var idx = url.IndexOf(";base64,", StringComparison.OrdinalIgnoreCase);
            if (idx < 0) return (null, 0, false);
            try
            {
                var bytes = Convert.FromBase64String(url[(idx + 8)..]);
                return bytes.Length is > 0 and <= MaxSourceBytes ? (bytes, bytes.Length, false) : (null, 0, false);
            }
            catch
            {
                return (null, 0, false);
            }
        }
        if (url.StartsWith("file:///", StringComparison.OrdinalIgnoreCase) && Uri.TryCreate(url, UriKind.Absolute, out var file))
        {
            var info = new FileInfo(file.LocalPath);
            if (!info.Exists || info.Length < 64 || info.Length > MaxSourceBytes) return (null, 0, false);
            using var fs = new FileStream(file.LocalPath, FileMode.Open, FileAccess.Read, FileShare.Read, 16384, useAsync: true);
            return await ReadStreamPooledAsync(fs, (int)info.Length, CancellationToken.None).ConfigureAwait(false);
        }
        using var response = await Http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false);
        if (!response.IsSuccessStatusCode || response.Content.Headers.ContentLength > MaxSourceBytes) return (null, 0, false);
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        await using var stream = await response.Content.ReadAsStreamAsync(deadline.Token).ConfigureAwait(false);
        var hint = response.Content.Headers.ContentLength is > 0 and <= MaxSourceBytes
            ? (int)response.Content.Headers.ContentLength.Value
            : 32768;
        return await ReadStreamPooledAsync(stream, hint, deadline.Token).ConfigureAwait(false);
    }

    private static async Task<(byte[]? Buffer, int Length, bool Pooled)> ReadStreamPooledAsync(
        Stream stream,
        int initialHint,
        CancellationToken ct)
    {
        var capacity = Math.Clamp(initialHint, 16384, MaxSourceBytes);
        var pooled = capacity <= MaxPooledBufferBytes;
        var buffer = pooled ? ArrayPool<byte>.Shared.Rent(capacity) : new byte[capacity];
        var total = 0;
        try
        {
            while (true)
            {
                if (total == buffer.Length)
                {
                    if (total >= MaxSourceBytes)
                    {
                        if (pooled) ArrayPool<byte>.Shared.Return(buffer);
                        return (null, 0, false);
                    }
                    var nextCap = Math.Min(MaxSourceBytes, buffer.Length * 2);
                    var nextPooled = nextCap <= MaxPooledBufferBytes;
                    var nextBuf = nextPooled ? ArrayPool<byte>.Shared.Rent(nextCap) : new byte[nextCap];
                    Buffer.BlockCopy(buffer, 0, nextBuf, 0, total);
                    if (pooled) ArrayPool<byte>.Shared.Return(buffer);
                    buffer = nextBuf;
                    pooled = nextPooled;
                }
                var read = await stream.ReadAsync(buffer.AsMemory(total, buffer.Length - total), ct).ConfigureAwait(false);
                if (read == 0) break;
                total += read;
            }
            if (total < 64)
            {
                if (pooled) ArrayPool<byte>.Shared.Return(buffer);
                return (null, 0, false);
            }
            return (buffer, total, pooled);
        }
        catch
        {
            if (pooled) ArrayPool<byte>.Shared.Return(buffer);
            throw;
        }
    }

    private static BitmapSource? DecodeDetachedBitmap(byte[] buffer, int length, int decodeWidth)
    {
        try
        {
            return DecodeDetachedCore(buffer, length, decodeWidth);
        }
        catch (Exception ex) when (ex is NotSupportedException or IOException or FileFormatException
                                       or System.Runtime.InteropServices.COMException)
        {
            // 部分合法 JPEG（如仅含空 Exif\0\0 的 APP1 存根）会触发 WIC StreamRead，剥离 APP1 后重试一次。
            var sanitized = ArtworkJpegHelper.StripApp1Segments(buffer, length);
            if (sanitized is null) throw;
            return DecodeDetachedCore(sanitized, sanitized.Length, decodeWidth);
        }
    }

    private static BitmapSource? DecodeDetachedCore(byte[] buffer, int length, int decodeWidth)
    {
        using var ms = new MemoryStream(buffer, 0, length, writable: false);
        var decoded = new BitmapImage();
        decoded.BeginInit();
        decoded.CacheOption = BitmapCacheOption.OnLoad;
        decoded.DecodePixelWidth = decodeWidth;
        decoded.StreamSource = ms;
        decoded.EndInit();

        var w = decoded.PixelWidth;
        var h = decoded.PixelHeight;
        if (w <= 0 || h <= 0) return null;
        var fmt = decoded.Format;
        var stride = checked((w * fmt.BitsPerPixel + 7) / 8);
        var pixelBytes = checked(stride * h);
        var pixelPooled = pixelBytes <= MaxPooledBufferBytes;
        var pixels = pixelPooled ? ArrayPool<byte>.Shared.Rent(pixelBytes) : new byte[pixelBytes];
        try
        {
            decoded.CopyPixels(pixels, stride, 0);
            var detached = BitmapSource.Create(w, h, 96, 96, fmt, decoded.Palette, pixels, stride);
            detached.Freeze();
            return detached;
        }
        finally
        {
            if (pixelPooled) ArrayPool<byte>.Shared.Return(pixels);
        }
    }

    private static InFlightDownload AcquireSharedDownload(string url)
    {
        lock (DownloadsLock)
        {
            if (!Downloads.TryGetValue(url, out var slot))
            {
                slot = new InFlightDownload { Task = ReadSourcePooledAsync(url) };
                Downloads[url] = slot;
            }
            slot.Waiters++;
            return slot;
        }
    }

    private static void ReleaseSharedDownload(string url, InFlightDownload slot, byte[]? buffer, bool pooled)
    {
        var shouldReturn = false;
        lock (DownloadsLock)
        {
            slot.Waiters--;
            if (slot.Waiters <= 0)
            {
                if (Downloads.TryGetValue(url, out var cur) && ReferenceEquals(cur, slot))
                {
                    Downloads.Remove(url);
                }
                shouldReturn = pooled && buffer is not null;
            }
        }
        if (shouldReturn && buffer is not null)
        {
            ArrayPool<byte>.Shared.Return(buffer);
        }
    }

    private static async Task<BitmapSource?> LoadCoreAsync(string url, int decodeWidth, string cacheKey)
    {
        var slot = AcquireSharedDownload(url);
        byte[]? buffer = null;
        var pooled = false;
        try
        {
            var result = await slot.Task.ConfigureAwait(false);
            buffer = result.Buffer;
            pooled = result.Pooled;
            if (buffer is null || result.Length < 64) return null;

            var bmp = DecodeDetachedBitmap(buffer, result.Length, decodeWidth);
            if (bmp is null) return null;

            PutCached(cacheKey, bmp);
            return bmp;
        }
        catch
        {
            return null;
        }
        finally
        {
            ReleaseSharedDownload(url, slot, buffer, pooled);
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
