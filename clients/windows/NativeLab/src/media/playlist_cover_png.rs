// PNG 歌单封面严格结构与完整解压校验：核验所有数据块 CRC32、禁止隐私元数据块并限资源完整解压 IDAT/Adler32/扫描行过滤字节。

const MAX_PNG_DIM: usize = 512;
const MAX_PNG_RAW_BYTES: usize = MAX_PNG_DIM * (MAX_PNG_DIM * 8 + 1);

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> BitReader<'a> {
    fn read_bits(&mut self, n: usize) -> Result<u32, String> {
        let mut val = 0u32;
        for i in 0..n {
            let byte_idx = self.bit_pos >> 3;
            if byte_idx >= self.data.len() {
                return Err("PNG 压缩流意外截断".into());
            }
            val |= (((self.data[byte_idx] >> (self.bit_pos & 7)) & 1) as u32) << i;
            self.bit_pos += 1;
        }
        Ok(val)
    }

    fn align_byte(&mut self) {
        let rem = self.bit_pos & 7;
        if rem != 0 {
            self.bit_pos += 8 - rem;
        }
    }

    fn read_u16_le(&mut self) -> Result<u16, String> {
        let idx = self.bit_pos >> 3;
        if idx + 2 > self.data.len() {
            return Err("PNG 非压缩块头部截断".into());
        }
        self.bit_pos += 16;
        Ok(u16::from_le_bytes([self.data[idx], self.data[idx + 1]]))
    }
}

struct HuffTable {
    max_bits: usize,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

fn build_huff(lengths: &[u8]) -> Result<HuffTable, String> {
    let mut counts = [0u16; 16];
    let mut max_bits = 0usize;
    for &l in lengths {
        if l > 15 {
            return Err("PNG Huffman 码长非法".into());
        }
        if l > 0 {
            counts[l as usize] += 1;
            max_bits = max_bits.max(l as usize);
        }
    }
    let mut offsets = [0usize; 16];
    let mut total = 0usize;
    for b in 1..=15 {
        offsets[b] = total;
        total += counts[b] as usize;
    }
    let mut symbols = vec![0u16; total];
    for (sym, &l) in lengths.iter().enumerate() {
        if l > 0 {
            symbols[offsets[l as usize]] = sym as u16;
            offsets[l as usize] += 1;
        }
    }
    Ok(HuffTable { max_bits, counts, symbols })
}

fn decode_sym(br: &mut BitReader<'_>, table: &HuffTable) -> Result<u16, String> {
    let (mut code, mut first, mut index) = (0i32, 0i32, 0usize);
    for len in 1..=table.max_bits {
        code = (code << 1) | (br.read_bits(1)? as i32);
        let count = table.counts[len] as i32;
        if code - count < first {
            return Ok(table.symbols[index + (code - first) as usize]);
        }
        index += count as usize;
        first = (first + count) << 1;
    }
    Err("PNG Huffman 编码非法".into())
}

fn inflate_zlib_bounded(zlib: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    if zlib.len() < 6 {
        return Err("PNG IDAT 压缩流过短".into());
    }
    let (cmf, flg) = (zlib[0], zlib[1]);
    if (cmf & 0x0f) != 8 || (cmf >> 4) > 7 || (((cmf as u16) << 8) | (flg as u16)) % 31 != 0 || (flg & 0x20) != 0 {
        return Err("PNG zlib 头部非法".into());
    }
    let payload = &zlib[2..zlib.len() - 4];
    let expected_adler = u32::from_be_bytes(zlib[zlib.len() - 4..].try_into().unwrap());
    let mut br = BitReader { data: payload, bit_pos: 0 };
    let mut out = Vec::with_capacity(expected_len.min(MAX_PNG_RAW_BYTES));

    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [usize; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [usize; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
    ];
    const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

    let mut is_final = 0u32;
    while is_final == 0 {
        is_final = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        if btype == 0 {
            br.align_byte();
            let len = br.read_u16_le()? as usize;
            let nlen = br.read_u16_le()? as usize;
            if (len ^ 0xffff) != nlen {
                return Err("PNG 非压缩块长度校验失败".into());
            }
            let pos = br.bit_pos >> 3;
            if pos + len > payload.len() || out.len() + len > expected_len.max(MAX_PNG_RAW_BYTES) {
                return Err("PNG 非压缩块截断或越界".into());
            }
            out.extend_from_slice(&payload[pos..pos + len]);
            br.bit_pos += len * 8;
        } else if btype == 1 || btype == 2 {
            let (lit_tbl, dist_tbl) = if btype == 1 {
                let mut lit = vec![0u8; 288];
                lit[0..144].fill(8);
                lit[144..256].fill(9);
                lit[256..280].fill(7);
                lit[280..288].fill(8);
                (build_huff(&lit)?, build_huff(&vec![5u8; 32])?)
            } else {
                let hlit = br.read_bits(5)? as usize + 257;
                let hdist = br.read_bits(5)? as usize + 1;
                let hclen = br.read_bits(4)? as usize + 4;
                let mut cl_lens = [0u8; 19];
                for i in 0..hclen {
                    cl_lens[CL_ORDER[i]] = br.read_bits(3)? as u8;
                }
                let cl_tbl = build_huff(&cl_lens)?;
                let mut lens = Vec::with_capacity(hlit + hdist);
                while lens.len() < hlit + hdist {
                    let sym = decode_sym(&mut br, &cl_tbl)?;
                    if sym <= 15 {
                        lens.push(sym as u8);
                    } else {
                        let (rep, val) = match sym {
                            16 => {
                                let prev = *lens.last().ok_or_else(|| "PNG 动态表前值缺失".to_owned())?;
                                (br.read_bits(2)? as usize + 3, prev)
                            }
                            17 => (br.read_bits(3)? as usize + 3, 0u8),
                            18 => (br.read_bits(7)? as usize + 11, 0u8),
                            _ => return Err("PNG 动态表符号非法".into()),
                        };
                        if lens.len() + rep > hlit + hdist {
                            return Err("PNG 动态表长度越界".into());
                        }
                        lens.extend(std::iter::repeat_n(val, rep));
                    }
                }
                (build_huff(&lens[..hlit])?, build_huff(&lens[hlit..])?)
            };
            loop {
                let sym = decode_sym(&mut br, &lit_tbl)? as usize;
                if sym < 256 {
                    if out.len() >= expected_len.max(MAX_PNG_RAW_BYTES) {
                        return Err("PNG 解压数据超出声明像素体积".into());
                    }
                    out.push(sym as u8);
                } else if sym == 256 {
                    break;
                } else if sym <= 285 {
                    let len = LEN_BASE[sym - 257] + br.read_bits(LEN_EXTRA[sym - 257])? as usize;
                    let dsym = decode_sym(&mut br, &dist_tbl)? as usize;
                    if dsym >= 30 {
                        return Err("PNG 距离码非法".into());
                    }
                    let dist = DIST_BASE[dsym] + br.read_bits(DIST_EXTRA[dsym])? as usize;
                    if dist == 0 || dist > out.len() || out.len() + len > expected_len.max(MAX_PNG_RAW_BYTES) {
                        return Err("PNG LZ77 回溯越界".into());
                    }
                    for _ in 0..len {
                        let b = out[out.len() - dist];
                        out.push(b);
                    }
                } else {
                    return Err("PNG 符号越界".into());
                }
            }
        } else {
            return Err("PNG 压缩块类型非法".into());
        }
    }
    if out.len() != expected_len {
        return Err("PNG 像素扫描行不完整或被截断".into());
    }
    if adler32(&out) != expected_adler {
        return Err("PNG IDAT Adler32 校验失败".into());
    }
    Ok(out)
}

pub(crate) fn verify_clean_png_strict(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 33 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("PNG 封面文件过短或头部非法".into());
    }
    let (mut off, mut seen_ihdr, mut seen_iend) = (8usize, false, false);
    let (mut w, mut h, mut bit_depth, mut color_type, mut interlace) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let mut idat = Vec::new();
    while off + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        if off + 12 + len > bytes.len() {
            return Err("PNG 封面数据块截断".into());
        }
        let ctype = &bytes[off + 4..off + 8];
        let payload = &bytes[off + 8..off + 8 + len];
        let expected_crc = u32::from_be_bytes(bytes[off + 8 + len..off + 12 + len].try_into().unwrap());
        if crc32(&bytes[off + 4..off + 8 + len]) != expected_crc {
            return Err("PNG 封面数据块 CRC32 校验失败".into());
        }
        if matches!(ctype, b"eXIf" | b"iCCP" | b"tEXt" | b"zTXt" | b"iTXt" | b"tIME" | b"pCAL" | b"sCAL") {
            return Err("歌单封面包含禁止保留的 PNG 隐私元数据块".into());
        }
        if ctype == b"IHDR" {
            if seen_ihdr || len != 13 {
                return Err("PNG IHDR 块非法".into());
            }
            w = u32::from_be_bytes(payload[0..4].try_into().unwrap()) as usize;
            h = u32::from_be_bytes(payload[4..8].try_into().unwrap()) as usize;
            bit_depth = payload[8];
            color_type = payload[9];
            if payload[10] != 0 || payload[11] != 0 || payload[12] > 1 {
                return Err("PNG 压缩/滤波/隔行参数非法".into());
            }
            interlace = payload[12];
            seen_ihdr = true;
        } else if ctype == b"IDAT" {
            if !seen_ihdr {
                return Err("PNG IDAT 位于 IHDR 之前".into());
            }
            idat.extend_from_slice(payload);
        } else if ctype == b"IEND" {
            if len != 0 {
                return Err("PNG IEND 块非法".into());
            }
            seen_iend = true;
            off += 12;
            break;
        }
        off += 12 + len;
    }
    if !seen_ihdr || !seen_iend || off != bytes.len() || idat.is_empty() {
        return Err("PNG 封面缺少关键块或存在尾随数据".into());
    }
    if w == 0 || h == 0 || w > MAX_PNG_DIM || h > MAX_PNG_DIM {
        return Err("PNG 封面尺寸超出限制".into());
    }
    let samples = match color_type {
        0 | 3 => 1usize,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("PNG 色彩类型非法".into()),
    };
    if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16) {
        return Err("PNG 位深非法".into());
    }
    let row_bytes = (w * samples * bit_depth as usize).div_ceil(8);
    let expected_raw = if interlace == 0 {
        h * (1 + row_bytes)
    } else {
        const PASSES: [(usize, usize, usize, usize); 7] = [
            (0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2),
        ];
        PASSES.iter().map(|&(xs, ys, xd, yd)| {
            let pw = if w > xs { (w - xs).div_ceil(xd) } else { 0 };
            let ph = if h > ys { (h - ys).div_ceil(yd) } else { 0 };
            if pw > 0 && ph > 0 { ph * (1 + (pw * samples * bit_depth as usize).div_ceil(8)) } else { 0 }
        }).sum()
    };
    let raw = inflate_zlib_bounded(&idat, expected_raw)?;
    if interlace == 0 {
        let stride = 1 + row_bytes;
        for row in 0..h {
            if raw[row * stride] > 4 {
                return Err("PNG 扫描行过滤字节非法".into());
            }
        }
    }
    Ok(())
}
