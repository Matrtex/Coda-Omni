// Windows WPF 歌单自选封面编解码与校验服务：WIC 1:1 居中裁剪缩放（<=512px）、重编码去元数据与 128 KiB / 4 MiB 限制。

using System.IO;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CodaOmni.Windows.Services;

public sealed class PlaylistCoverImage
{
    [JsonPropertyName("mimeType")]
    public string MimeType { get; set; } = "image/jpeg";

    [JsonPropertyName("width")]
    public int Width { get; set; }

    [JsonPropertyName("height")]
    public int Height { get; set; }

    [JsonPropertyName("dataBase64")]
    public string DataBase64 { get; set; } = string.Empty;

    public string ToDataUri() => $"data:{MimeType};base64,{DataBase64}";
}

public static class PlaylistCoverService
{
    public const int MaxDimension = 512;
    public const int MaxBytes = 128 * 1024;
    public const int TotalMaxBytes = 4 * 1024 * 1024;
    private const int MaxInputFileBytes = 16 * 1024 * 1024;
    private const long MaxInputPixels = 16L * 1024 * 1024;

    private static readonly Regex Base64Regex = new(@"^[A-Za-z0-9+/]+={0,2}$", RegexOptions.Compiled);
    private static readonly int[] JpegQualities = { 88, 80, 72, 62, 52, 42 };
    private static readonly int[] CandidateSides = { MaxDimension, 384, 256, 192 };

    public static byte[] DecodeBase64Strict(string raw)
    {
        if (string.IsNullOrEmpty(raw) || raw.Length % 4 != 0 || !Base64Regex.IsMatch(raw))
            throw new InvalidDataException("歌单封面 dataBase64 编码非法");
        var pad = raw.EndsWith("==", StringComparison.Ordinal) ? 2 : (raw.EndsWith('=') ? 1 : 0);
        var est = (raw.Length / 4) * 3 - pad;
        if (est <= 0 || est > MaxBytes)
            throw new InvalidDataException("单张歌单封面体积超出限制（最大 128 KiB）");
        byte[] bytes;
        try
        {
            bytes = Convert.FromBase64String(raw);
        }
        catch (FormatException)
        {
            throw new InvalidDataException("歌单封面 Base64 解码失败");
        }
        if (bytes.Length != est || bytes.Length > MaxBytes)
            throw new InvalidDataException("歌单封面 Base64 字节长度不一致");
        return bytes;
    }

    private static int ReadU16BE(byte[] b, int off) => (b[off] << 8) | b[off + 1];
    private static int ReadU32BE(byte[] b, int off) => (b[off] << 24) | (b[off + 1] << 16) | (b[off + 2] << 8) | b[off + 3];
    private static int ReadU16LE(byte[] b, int off) => b[off] | (b[off + 1] << 8);
    private static int ReadU24LE(byte[] b, int off) => b[off] | (b[off + 1] << 8) | (b[off + 2] << 16);

    public static (int Width, int Height)? ProbeImageDimensions(byte[] bytes, string mimeType)
    {
        if (mimeType == "image/png")
        {
            if (bytes.Length < 24 || bytes[0] != 0x89 || bytes[1] != 0x50 || bytes[2] != 0x4E || bytes[3] != 0x47
                || bytes[4] != 0x0D || bytes[5] != 0x0A || bytes[6] != 0x1A || bytes[7] != 0x0A)
                return null;
            if (bytes[12] != 0x49 || bytes[13] != 0x48 || bytes[14] != 0x44 || bytes[15] != 0x52)
                return null;
            var w = ReadU32BE(bytes, 16);
            var h = ReadU32BE(bytes, 20);
            return w > 0 && h > 0 ? (w, h) : null;
        }
        if (mimeType == "image/jpeg")
        {
            if (bytes.Length < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8) return null;
            var i = 2;
            while (i + 3 < bytes.Length)
            {
                if (bytes[i] != 0xFF) return null;
                while (i < bytes.Length && bytes[i] == 0xFF) i++;
                if (i >= bytes.Length) return null;
                var marker = bytes[i++];
                if (marker is 0xD9 or 0xDA) break;
                if (marker == 0x01 || marker is >= 0xD0 and <= 0xD7) continue;
                if (i + 2 > bytes.Length) return null;
                var segLen = ReadU16BE(bytes, i);
                if (segLen < 2 || i + segLen > bytes.Length) return null;
                if (marker is (>= 0xC0 and <= 0xC3) or (>= 0xC5 and <= 0xC7) or (>= 0xC9 and <= 0xCB) or (>= 0xCD and <= 0xCF))
                {
                    if (segLen < 7) return null;
                    var h = ReadU16BE(bytes, i + 3);
                    var w = ReadU16BE(bytes, i + 5);
                    return w > 0 && h > 0 ? (w, h) : null;
                }
                i += segLen;
            }
            return null;
        }
        if (mimeType == "image/webp")
        {
            if (bytes.Length < 30 || bytes[0] != 0x52 || bytes[1] != 0x49 || bytes[2] != 0x46 || bytes[3] != 0x46
                || bytes[8] != 0x57 || bytes[9] != 0x45 || bytes[10] != 0x42 || bytes[11] != 0x50)
                return null;
            var chunk = System.Text.Encoding.ASCII.GetString(bytes, 12, 4);
            if (chunk == "VP8X" && bytes.Length >= 30)
                return (ReadU24LE(bytes, 24) + 1, ReadU24LE(bytes, 27) + 1);
            if (chunk == "VP8 " && bytes.Length >= 30 && bytes[23] == 0x9D && bytes[24] == 0x01 && bytes[25] == 0x2A)
                return (ReadU16LE(bytes, 26) & 0x3FFF, ReadU16LE(bytes, 28) & 0x3FFF);
            if (chunk == "VP8L" && bytes.Length >= 25 && bytes[20] == 0x2F)
            {
                var w = 1 + (((bytes[22] & 0x3F) << 8) | bytes[21]);
                var h = 1 + (((bytes[24] & 0x0F) << 10) | (bytes[23] << 2) | ((bytes[22] & 0xC0) >> 6));
                return (w, h);
            }
            return null;
        }
        return null;
    }

    public static (PlaylistCoverImage Cover, int ByteLength) Validate(PlaylistCoverImage cover)
    {
        var mime = cover.MimeType?.Trim().ToLowerInvariant() ?? string.Empty;
        if (mime is not ("image/jpeg" or "image/png" or "image/webp"))
            throw new InvalidDataException($"不支持的歌单封面类型: {cover.MimeType}");
        if (cover.Width < 1 || cover.Width > MaxDimension || cover.Height < 1 || cover.Height > MaxDimension)
            throw new InvalidDataException("歌单封面尺寸超出 1–512 像素限制");
        var bytes = DecodeBase64Strict(cover.DataBase64);
        var probed = ProbeImageDimensions(bytes, mime)
            ?? throw new InvalidDataException("歌单封面图片数据损坏或与声明的 mimeType 不符");
        if (probed.Width != cover.Width || probed.Height != cover.Height)
            throw new InvalidDataException($"歌单封面声明尺寸 ({cover.Width}x{cover.Height}) 与实际尺寸 ({probed.Width}x{probed.Height}) 不符");
        return (new PlaylistCoverImage
        {
            MimeType = mime,
            Width = cover.Width,
            Height = cover.Height,
            DataBase64 = cover.DataBase64,
        }, bytes.Length);
    }

    public static (PlaylistCoverImage Cover, int ByteLength) ValidateJsonNode(JsonNode? raw)
    {
        if (raw is not JsonObject map) throw new InvalidDataException("歌单 coverImage 必须为对象");
        var norm = new JsonObject();
        foreach (var (k, v) in map)
        {
            if (string.IsNullOrEmpty(k)) continue;
            var camel = char.ToLowerInvariant(k[0]) + k[1..];
            if (!norm.ContainsKey(camel)) norm[camel] = v?.DeepClone();
        }
        foreach (var (k, _) in norm)
        {
            if (k is not ("mimeType" or "width" or "height" or "dataBase64"))
                throw new InvalidDataException($"歌单 coverImage 包含非法额外字段: {k}");
        }
        if (norm["mimeType"] is not JsonValue mv || !mv.TryGetValue<string>(out var mime))
            throw new InvalidDataException("歌单封面缺少 mimeType");
        if (norm["width"] is not JsonValue wv || wv.TryGetValue<bool>(out _) || !wv.TryGetValue<int>(out var w))
            throw new InvalidDataException("歌单封面 width 必须为整数");
        if (norm["height"] is not JsonValue hv || hv.TryGetValue<bool>(out _) || !hv.TryGetValue<int>(out var h))
            throw new InvalidDataException("歌单封面 height 必须为整数");
        if (norm["dataBase64"] is not JsonValue dv || !dv.TryGetValue<string>(out var b64))
            throw new InvalidDataException("歌单封面缺少 dataBase64");
        return Validate(new PlaylistCoverImage
        {
            MimeType = mime,
            Width = w,
            Height = h,
            DataBase64 = b64,
        });
    }

    public static PlaylistCoverImage ProcessLocalCoverFile(string path)
    {
        var info = new FileInfo(path);
        if (!info.Exists) throw new FileNotFoundException("未找到所选图片文件", path);
        if (info.Length <= 0) throw new InvalidDataException("所选图片文件为空");
        if (info.Length > MaxInputFileBytes) throw new InvalidDataException("所选图片文件超过 16 MiB 上限");
        return ProcessLocalCoverBytes(File.ReadAllBytes(path));
    }

    /// 解码本地图片字节，1:1 居中裁剪并缩放至 <=512px，重编码为无元数据 JPEG（<=128 KiB）。
    public static PlaylistCoverImage ProcessLocalCoverBytes(byte[] rawBytes)
    {
        if (rawBytes.Length == 0) throw new InvalidDataException("所选图片文件为空");
        if (rawBytes.Length > MaxInputFileBytes) throw new InvalidDataException("所选图片文件超过 16 MiB 上限");

        BitmapFrame frame;
        try
        {
            using var ms = new MemoryStream(rawBytes, writable: false);
            var decoder = BitmapDecoder.Create(ms, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad);
            if (decoder.Frames.Count == 0) throw new InvalidDataException("图片不包含有效图像帧");
            frame = decoder.Frames[0];
        }
        catch (InvalidDataException) { throw; }
        catch
        {
            throw new InvalidDataException("无法解码图片，文件可能已损坏或格式不受支持");
        }

        var w = frame.PixelWidth;
        var h = frame.PixelHeight;
        var cropSide = Math.Min(w, h);
        if (cropSide < 1 || Math.Max(w, h) > 8192 || (long)w * h > MaxInputPixels)
            throw new InvalidDataException("图片尺寸无效或超出安全解码上限");

        var cropped = new CroppedBitmap(frame, new Int32Rect((w - cropSide) / 2, (h - cropSide) / 2, cropSide, cropSide));
        var bgr = new FormatConvertedBitmap(cropped, PixelFormats.Bgr24, null, 0);
        bgr.Freeze();

        var seenSides = new HashSet<int>();
        foreach (var limit in CandidateSides)
        {
            var side = Math.Min(cropSide, limit);
            if (side < 1 || !seenSides.Add(side)) continue;
            BitmapSource target = bgr;
            if (side < cropSide)
            {
                var scale = (double)side / cropSide;
                var scaled = new TransformedBitmap(bgr, new ScaleTransform(scale, scale));
                scaled.Freeze();
                target = scaled;
            }
            var stride = target.PixelWidth * 3;
            var pixels = new byte[stride * target.PixelHeight];
            target.CopyPixels(pixels, stride, 0);
            var cleanBitmap = BitmapSource.Create(
                target.PixelWidth, target.PixelHeight, 96, 96, PixelFormats.Bgr24, null, pixels, stride);
            cleanBitmap.Freeze();

            foreach (var quality in JpegQualities)
            {
                using var outStream = new MemoryStream();
                var encoder = new JpegBitmapEncoder { QualityLevel = quality };
                encoder.Frames.Add(BitmapFrame.Create(cleanBitmap));
                encoder.Save(outStream);
                var encoded = outStream.ToArray();
                if (encoded.Length <= MaxBytes)
                {
                    var cover = new PlaylistCoverImage
                    {
                        MimeType = "image/jpeg",
                        Width = cleanBitmap.PixelWidth,
                        Height = cleanBitmap.PixelHeight,
                        DataBase64 = Convert.ToBase64String(encoded),
                    };
                    return Validate(cover).Cover;
                }
            }
        }
        throw new InvalidDataException("封面压缩后仍超过 128 KiB 限制，请换用更简洁的图片");
    }
}
