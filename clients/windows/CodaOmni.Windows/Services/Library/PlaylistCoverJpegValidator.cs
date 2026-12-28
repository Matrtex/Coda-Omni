// Windows WPF JPEG 歌单封面隐私元数据拦截与 baseline Huffman MCU 熵流严格校验器。

using System.IO;

namespace CodaOmni.Windows.Services;

internal static class PlaylistCoverJpegValidator
{
    private sealed record JpegHuff(int MaxBits, Dictionary<int, byte> Codes);

    private static int ReadU16BE(byte[] b, int off) => (b[off] << 8) | b[off + 1];

    private static JpegHuff BuildHuff(byte[] bytes, int countsOff, int symsOff)
    {
        var codes = new Dictionary<int, byte>(256);
        int code = 0, idx = 0, maxBits = 0;
        for (var bl = 1; bl <= 16; bl++)
        {
            var cnt = bytes[countsOff + bl - 1];
            if (cnt > 0) maxBits = bl;
            for (var k = 0; k < cnt; k++)
            {
                codes[(bl << 16) | code] = bytes[symsOff + idx++];
                code++;
            }
            code <<= 1;
        }
        if (code > (1 << 17)) throw new InvalidDataException("JPEG Huffman 码表溢出");
        return new JpegHuff(maxBits, codes);
    }

    public static void VerifyCleanJpegStrict(byte[] bytes, int expectedW, int expectedH)
    {
        if (bytes.Length < 32 || bytes[0] != 0xFF || bytes[1] != 0xD8)
            throw new InvalidDataException("JPEG 封面头部非法");
        var i = 2;
        var dqt = new HashSet<int>();
        var dcHuff = new Dictionary<int, JpegHuff>();
        var acHuff = new Dictionary<int, JpegHuff>();
        var comps = new List<(int Id, int H, int V, int Tq)>();
        int dri = 0, sofMarker = 0;
        bool seenSos = false, seenEoi = false;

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
            int s0 = i + 2, s1 = i + segLen;

            if (marker is 0xE1 or 0xEC or 0xED or 0xFE)
                throw new InvalidDataException("歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）");
            if (marker is >= 0xE2 and <= 0xEF)
            {
                var head = System.Text.Encoding.Latin1.GetString(bytes, s0, Math.Min(64, segLen - 2)).ToLowerInvariant();
                if (head.Contains("exif", StringComparison.Ordinal) || head.Contains("xap", StringComparison.Ordinal)
                    || head.Contains("gps", StringComparison.Ordinal) || head.Contains("photoshop", StringComparison.Ordinal)
                    || head.Contains("icc_profile", StringComparison.Ordinal))
                    throw new InvalidDataException("歌单封面包含禁止保留的 JPEG 元数据");
            }
            else if (marker == 0xDB)
            {
                var p = s0;
                while (p < s1)
                {
                    int pq = bytes[p] >> 4, tq = bytes[p] & 0x0F;
                    p++;
                    if (pq > 1 || tq > 3) throw new InvalidDataException("JPEG DQT 参数非法");
                    var sz = pq == 0 ? 64 : 128;
                    if (p + sz > s1) throw new InvalidDataException("JPEG DQT 表截断");
                    dqt.Add(tq);
                    p += sz;
                }
            }
            else if (marker == 0xC4)
            {
                var p = s0;
                while (p < s1)
                {
                    if (p + 17 > s1) throw new InvalidDataException("JPEG DHT 表截断");
                    int tc = bytes[p] >> 4, th = bytes[p] & 0x0F;
                    p++;
                    if (tc > 1 || th > 3) throw new InvalidDataException("JPEG DHT 标识非法");
                    var total = 0;
                    for (var k = 0; k < 16; k++) total += bytes[p + k];
                    if (total > 256 || p + 16 + total > s1) throw new InvalidDataException("JPEG DHT 符号表溢出");
                    var tbl = BuildHuff(bytes, p, p + 16);
                    if (tc == 0) dcHuff[th] = tbl; else acHuff[th] = tbl;
                    p += 16 + total;
                }
            }
            else if (marker == 0xDD)
            {
                if (segLen != 4) throw new InvalidDataException("JPEG DRI 段非法");
                dri = ReadU16BE(bytes, s0);
            }
            else if (marker is (>= 0xC0 and <= 0xC3) or (>= 0xC5 and <= 0xC7))
            {
                if (segLen < 8) throw new InvalidDataException("JPEG SOF 过短");
                int prec = bytes[s0], h = ReadU16BE(bytes, s0 + 1), w = ReadU16BE(bytes, s0 + 3), nf = bytes[s0 + 5];
                if (prec != 8 || w != expectedW || h != expectedH || (nf != 1 && nf != 3) || segLen != 8 + nf * 3)
                    throw new InvalidDataException("JPEG SOF 参数或尺寸非法");
                comps.Clear();
                for (var k = 0; k < nf; k++)
                {
                    int cid = bytes[s0 + 6 + k * 3], hv = bytes[s0 + 7 + k * 3], tq = bytes[s0 + 8 + k * 3];
                    int hs = hv >> 4, vs = hv & 0x0F;
                    if (hs is < 1 or > 4 || vs is < 1 or > 4 || tq > 3) throw new InvalidDataException("JPEG SOF 采样因子非法");
                    comps.Add((cid, hs, vs, tq));
                }
                sofMarker = marker;
            }
            else if (marker == 0xDA)
            {
                if (sofMarker == 0 || comps.Count == 0 || comps.Any(c => !dqt.Contains(c.Tq)))
                    throw new InvalidDataException("JPEG 缺少帧头或量化表");
                seenSos = true;
                if (sofMarker is not (0xC0 or 0xC1))
                {
                    i = s1;
                    while (i < bytes.Length)
                    {
                        if (bytes[i++] != 0xFF) continue;
                        while (i < bytes.Length && bytes[i] == 0xFF) i++;
                        if (i >= bytes.Length) throw new InvalidDataException("JPEG 熵流意外截断");
                        var nxt = bytes[i++];
                        if (nxt == 0x00 || nxt is >= 0xD0 and <= 0xD7) continue;
                        if (nxt == 0xD9) { seenEoi = true; break; }
                        i -= 2;
                        break;
                    }
                    if (seenEoi) break;
                    continue;
                }
                var ns = bytes[s0];
                if (ns < 1 || ns > comps.Count || segLen != 6 + ns * 2) throw new InvalidDataException("JPEG SOS 扫描头非法");
                var scanComps = new List<(int Blocks, JpegHuff Dc, JpegHuff Ac)>(ns);
                for (var k = 0; k < ns; k++)
                {
                    int cs = bytes[s0 + 1 + k * 2], tdTa = bytes[s0 + 2 + k * 2];
                    var idxComp = comps.FindIndex(c => c.Id == cs);
                    if (idxComp < 0 || !dcHuff.TryGetValue(tdTa >> 4, out var dct) || !acHuff.TryGetValue(tdTa & 0x0F, out var act))
                        throw new InvalidDataException("JPEG SOS 分量或 Huffman 表缺失");
                    var c = comps[idxComp];
                    scanComps.Add((ns == 1 ? 1 : c.H * c.V, dct, act));
                }
                if (bytes[s0 + 1 + ns * 2] != 0 || bytes[s0 + 2 + ns * 2] != 63 || bytes[s0 + 3 + ns * 2] != 0)
                    throw new InvalidDataException("JPEG baseline SOS 谱参数非法");
                int pos = s1, bitBuf = 0, bitCnt = 0;
                int NextBit()
                {
                    if (bitCnt == 0)
                    {
                        if (pos >= bytes.Length) throw new InvalidDataException("JPEG 熵流意外截断");
                        var b = bytes[pos++];
                        if (b == 0xFF)
                        {
                            if (pos >= bytes.Length) throw new InvalidDataException("JPEG 熵流填充字节截断");
                            if (bytes[pos] == 0x00) pos++;
                            else throw new InvalidDataException("JPEG 熵流提前遇到标记或像素体损坏");
                        }
                        bitBuf = b;
                        bitCnt = 8;
                    }
                    bitCnt--;
                    return (bitBuf >> bitCnt) & 1;
                }
                byte DecodeH(JpegHuff tbl)
                {
                    var code = 0;
                    for (var bl = 1; bl <= tbl.MaxBits; bl++)
                    {
                        code = (code << 1) | NextBit();
                        if (tbl.Codes.TryGetValue((bl << 16) | code, out var sym)) return sym;
                    }
                    throw new InvalidDataException("JPEG Huffman 熵流编码损坏");
                }
                var maxH = ns == 1 ? 1 : comps.Max(c => c.H);
                var maxV = ns == 1 ? 1 : comps.Max(c => c.V);
                var totalMcus = ((expectedW + 8 * maxH - 1) / (8 * maxH)) * ((expectedH + 8 * maxV - 1) / (8 * maxV));
                var rstIdx = 0;
                for (var mcu = 0; mcu < totalMcus; mcu++)
                {
                    foreach (var (blocks, dct, act) in scanComps)
                    {
                        for (var b = 0; b < blocks; b++)
                        {
                            var dcLen = DecodeH(dct);
                            if (dcLen > 11) throw new InvalidDataException("JPEG DC 幅度越界");
                            for (var z = 0; z < dcLen; z++) NextBit();
                            var k = 1;
                            while (k < 64)
                            {
                                var rs = DecodeH(act);
                                int r = rs >> 4, s = rs & 0x0F;
                                if (s == 0)
                                {
                                    if (r == 0) break;
                                    if (r == 15) { k += 16; if (k > 64) throw new InvalidDataException("JPEG AC ZRL 越界"); continue; }
                                    throw new InvalidDataException("JPEG AC 保留符号非法");
                                }
                                if (s > 10) throw new InvalidDataException("JPEG AC 幅度越界");
                                k += r;
                                if (k >= 64) throw new InvalidDataException("JPEG AC 系数索引越界");
                                for (var z = 0; z < s; z++) NextBit();
                                k++;
                            }
                        }
                    }
                    if (dri > 0 && (mcu + 1) % dri == 0 && mcu + 1 < totalMcus)
                    {
                        bitCnt = 0;
                        while (pos < bytes.Length && bytes[pos] == 0xFF) pos++;
                        if (pos >= bytes.Length || bytes[pos] != 0xD0 + (rstIdx & 7))
                            throw new InvalidDataException("JPEG DRI 重启标记缺失或不匹配");
                        pos++;
                        rstIdx++;
                    }
                }
                i = pos;
                continue;
            }
            i = s1;
        }
        if (sofMarker == 0 || !seenSos || !seenEoi || i != bytes.Length)
            throw new InvalidDataException("JPEG 封面截断、缺少 EOI 或存在尾随数据");
    }
}
