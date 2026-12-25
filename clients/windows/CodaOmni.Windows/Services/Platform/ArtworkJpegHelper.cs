// 兼容 Windows WIC 解码器：剥离畸形或空的 APP1 Exif 段以修复部分合法 JPEG 无法读取的问题。

using System.IO;

namespace CodaOmni.Windows.Services;

internal static class ArtworkJpegHelper
{
    /// 若输入为 JPEG 且包含 APP1 元数据段（如空 Exif\0\0 存根导致 WIC 抛 StreamRead），返回剥离后的字节数组。
    internal static byte[]? StripApp1Segments(byte[] buffer, int length)
    {
        if (length < 4 || buffer[0] != 0xFF || buffer[1] != 0xD8) return null;

        using var output = new MemoryStream(length);
        output.Write(buffer, 0, 2);
        var i = 2;
        var stripped = false;

        while (i + 1 < length)
        {
            if (buffer[i] != 0xFF) return null;
            var start = i;
            while (i < length && buffer[i] == 0xFF) i++;
            if (i >= length) return null;

            var marker = buffer[i++];
            if (marker is 0xDA or 0xD9)
            {
                output.Write(buffer, start, length - start);
                return stripped ? output.ToArray() : null;
            }
            if (marker is (>= 0xD0 and <= 0xD7) or 0x01)
            {
                output.Write(buffer, start, i - start);
                continue;
            }
            if (i + 2 > length) return null;
            var segLen = (buffer[i] << 8) | buffer[i + 1];
            if (segLen < 2 || i + segLen > length) return null;

            if (marker == 0xE1)
            {
                stripped = true;
            }
            else
            {
                output.Write(buffer, start, (i - start) + segLen);
            }
            i += segLen;
        }
        return null;
    }
}
