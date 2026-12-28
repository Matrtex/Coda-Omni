// Windows WPF 歌单自选封面编解码与校验服务：WIC 1:1 居中裁剪缩放（<=512px）、重编码去元数据与 128 KiB / 4 MiB 限制。

using System.IO;
using System.IO.Compression;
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

    private static uint ComputeCrc32(byte[] bytes, int offset, int length)
    {
        var crc = 0xFFFF_FFFFu;
        for (var i = 0; i < length; i++)
        {
            crc ^= bytes[offset + i];
            for (var b = 0; b < 8; b++)
                crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB8_8320u : crc >> 1;
        }
        return ~crc;
    }

    private static void VerifyCleanPngStrict(byte[] bytes)
    {
        if (bytes.Length < 33 || bytes[0] != 0x89 || bytes[1] != 0x50 || bytes[2] != 0x4E || bytes[3] != 0x47)
            throw new InvalidDataException("PNG 封面文件过短或头部非法");
        var off = 8;
        bool seenIhdr = false, seenIend = false;
        int w = 0, h = 0, bitDepth = 0, colorType = 0, interlace = 0;
        using var idat = new MemoryStream();
        while (off + 12 <= bytes.Length)
        {
            var len = ReadU32BE(bytes, off);
            if (len < 0 || off + 12L + len > bytes.Length) throw new InvalidDataException("PNG 封面数据块截断");
            var expectedCrc = (uint)ReadU32BE(bytes, off + 8 + len);
            if (ComputeCrc32(bytes, off + 4, 4 + len) != expectedCrc)
                throw new InvalidDataException("PNG 封面数据块 CRC32 校验失败");
            var ctype = System.Text.Encoding.ASCII.GetString(bytes, off + 4, 4);
            if (ctype is "eXIf" or "tEXt" or "zTXt" or "iTXt" or "tIME" or "pCAL" or "sCAL")
                throw new InvalidDataException($"歌单封面包含禁止保留的 PNG 隐私元数据块: {ctype}");
            if (ctype == "IHDR")
            {
                if (seenIhdr || len != 13) throw new InvalidDataException("PNG IHDR 块非法");
                w = ReadU32BE(bytes, off + 8);
                h = ReadU32BE(bytes, off + 12);
                bitDepth = bytes[off + 16];
                colorType = bytes[off + 17];
                if (bytes[off + 18] != 0 || bytes[off + 19] != 0 || bytes[off + 20] > 1)
                    throw new InvalidDataException("PNG 压缩/滤波/隔行参数非法");
                interlace = bytes[off + 20];
                seenIhdr = true;
            }
            else if (ctype == "IDAT")
            {
                if (!seenIhdr) throw new InvalidDataException("PNG IDAT 位于 IHDR 之前");
                idat.Write(bytes, off + 8, len);
            }
            else if (ctype == "IEND")
            {
                if (len != 0) throw new InvalidDataException("PNG IEND 块非法");
                seenIend = true;
                off += 12;
                break;
            }
            off += 12 + len;
        }
        if (!seenIhdr || !seenIend || off != bytes.Length || idat.Length == 0)
            throw new InvalidDataException("PNG 封面缺少关键块或存在尾随数据");
        var samples = colorType switch { 0 or 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => throw new InvalidDataException("PNG 色彩类型非法") };
        if (bitDepth is not (1 or 2 or 4 or 8 or 16) || w < 1 || h < 1 || w > MaxDimension || h > MaxDimension)
            throw new InvalidDataException("PNG 位深或尺寸非法");
        var rowBytes = (w * samples * bitDepth + 7) / 8;
        int expectedRaw;
        if (interlace == 0)
        {
            expectedRaw = h * (1 + rowBytes);
        }
        else
        {
            (int xs, int ys, int xd, int yd)[] passes = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
            expectedRaw = 0;
            foreach (var (xs, ys, xd, yd) in passes)
            {
                var pw = w > xs ? (w - xs + xd - 1) / xd : 0;
                var ph = h > ys ? (h - ys + yd - 1) / yd : 0;
                if (pw > 0 && ph > 0) expectedRaw += ph * (1 + (pw * samples * bitDepth + 7) / 8);
            }
        }
        idat.Position = 0;
        var raw = new byte[expectedRaw];
        try
        {
            using var z = new ZLibStream(idat, CompressionMode.Decompress, leaveOpen: true);
            var total = 0;
            while (total < expectedRaw)
            {
                var n = z.Read(raw, total, expectedRaw - total);
                if (n <= 0) break;
                total += n;
            }
            if (total != expectedRaw || z.ReadByte() != -1)
                throw new InvalidDataException("PNG 像素扫描行不完整或超出声明体积");
        }
        catch (InvalidDataException) { throw; }
        catch { throw new InvalidDataException("PNG 压缩流已损坏或被截断"); }
        if (interlace == 0)
        {
            var stride = 1 + rowBytes;
            for (var r = 0; r < h; r++)
                if (raw[r * stride] > 4) throw new InvalidDataException("PNG 扫描行过滤字节非法");
        }
    }

    private static void VerifyNoPrivacyMetadata(byte[] bytes, string mimeType)
    {
        if (mimeType == "image/png")
        {
            VerifyCleanPngStrict(bytes);
            return;
        }
        if (mimeType == "image/jpeg")
        {
            if (bytes.Length < 32 || bytes[0] != 0xFF || bytes[1] != 0xD8)
                throw new InvalidDataException("JPEG 封面头部非法");
            var i = 2;
            var seenEoi = false;
            while (i < bytes.Length)
            {
                if (bytes[i] != 0xFF) throw new InvalidDataException("JPEG 标记对齐损坏");
                while (i < bytes.Length && bytes[i] == 0xFF) i++;
                if (i >= bytes.Length) throw new InvalidDataException("JPEG 标记截断");
                var marker = bytes[i++];
                if (marker == 0xD9) { seenEoi = true; break; }
                if (marker == 0x01 || marker is >= 0xD0 and <= 0xD7) continue;
                if (i + 2 > bytes.Length) throw new InvalidDataException("JPEG 段长度截断");
                var segLen = ReadU16BE(bytes, i);
                if (segLen < 2 || i + segLen > bytes.Length) throw new InvalidDataException("JPEG 段内容截断");
                if (marker is 0xE1 or 0xEC or 0xED or 0xFE)
                    throw new InvalidDataException("歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）");
                if (marker is >= 0xE2 and <= 0xEF)
                {
                    var head = System.Text.Encoding.Latin1.GetString(bytes, i + 2, Math.Min(64, segLen - 2)).ToLowerInvariant();
                    if (head.Contains("exif", StringComparison.Ordinal) || head.Contains("xap", StringComparison.Ordinal)
                        || head.Contains("gps", StringComparison.Ordinal) || head.Contains("photoshop", StringComparison.Ordinal))
                        throw new InvalidDataException("歌单封面包含禁止保留的 JPEG 元数据");
                }
                if (marker == 0xDA)
                {
                    i += segLen;
                    while (i < bytes.Length)
                    {
                        if (bytes[i++] != 0xFF) continue;
                        while (i < bytes.Length && bytes[i] == 0xFF) i++;
                        if (i >= bytes.Length) throw new InvalidDataException("JPEG 熵流意外截断");
                        var next = bytes[i++];
                        if (next == 0x00 || next is >= 0xD0 and <= 0xD7) continue;
                        if (next == 0xD9) { seenEoi = true; break; }
                        i -= 2;
                        break;
                    }
                    if (seenEoi) break;
                    continue;
                }
                i += segLen;
            }
            if (!seenEoi || i != bytes.Length)
                throw new InvalidDataException("JPEG 封面截断、缺少 EOI 或存在尾随数据");
            return;
        }
        if (mimeType == "image/webp")
        {
            if (bytes.Length < 30) throw new InvalidDataException("WebP 封面过短");
            var riffSize = BitConverter.ToUInt32(bytes, 4);
            if (riffSize + 8L != bytes.Length) throw new InvalidDataException("WebP RIFF 容器长度不匹配");
            var off = 12;
            while (off + 8 <= bytes.Length)
            {
                var fourcc = System.Text.Encoding.ASCII.GetString(bytes, off, 4);
                var sz = (int)BitConverter.ToUInt32(bytes, off + 4);
                var end = off + 8 + sz + (sz & 1);
                if (sz < 0 || off + 8L + sz > bytes.Length || end > bytes.Length)
                    throw new InvalidDataException("WebP 数据块截断");
                if (fourcc is "EXIF" or "XMP " or "ICCP")
                    throw new InvalidDataException($"歌单封面包含禁止保留的 WebP 元数据块: {fourcc.Trim()}");
                off = end;
            }
            if (off != bytes.Length) throw new InvalidDataException("WebP 容器损坏");
        }
    }

    private static void VerifyFullDecodeWic(byte[] bytes, string mimeType, int expectedW, int expectedH)
    {
        try
        {
            using var ms = new MemoryStream(bytes, writable: false);
            BitmapDecoder decoder = mimeType switch
            {
                "image/png" => new PngBitmapDecoder(ms, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad),
                "image/jpeg" => new JpegBitmapDecoder(ms, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad),
                _ => BitmapDecoder.Create(ms, BitmapCreateOptions.IgnoreColorProfile, BitmapCacheOption.OnLoad),
            };
            if (decoder.Frames.Count == 0) throw new InvalidDataException("歌单封面缺少图像帧");
            var frame = decoder.Frames[0];
            if (frame.PixelWidth != expectedW || frame.PixelHeight != expectedH
                || frame.PixelWidth > MaxDimension || frame.PixelHeight > MaxDimension)
                throw new InvalidDataException("歌单封面实际解码尺寸与声明不符或超出上限");
            var conv = new FormatConvertedBitmap(frame, PixelFormats.Pbgra32, null, 0);
            var stride = frame.PixelWidth * 4;
            var pixels = new byte[stride * frame.PixelHeight];
            conv.CopyPixels(pixels, stride, 0);
        }
        catch (InvalidDataException) { throw; }
        catch
        {
            throw new InvalidDataException("歌单封面图像体损坏或被截断，完整解码失败");
        }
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
        VerifyNoPrivacyMetadata(bytes, mime);
        VerifyFullDecodeWic(bytes, mime, cover.Width, cover.Height);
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
