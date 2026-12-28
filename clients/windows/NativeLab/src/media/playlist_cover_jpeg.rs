// JPEG 歌单封面隐私元数据拦截与 baseline Huffman MCU 熵流严格校验。

use std::collections::{HashMap, HashSet};

struct JpegHuff {
    max_bits: usize,
    codes: HashMap<u32, u8>,
}

fn build_huff(counts: &[u8], syms: &[u8]) -> Result<JpegHuff, String> {
    let mut codes = HashMap::with_capacity(syms.len());
    let (mut code, mut idx, mut max_bits) = (0u32, 0usize, 0usize);
    for bl in 1..=16usize {
        let cnt = counts[bl - 1] as usize;
        if cnt > 0 {
            max_bits = bl;
        }
        for _ in 0..cnt {
            codes.insert(((bl as u32) << 16) | code, syms[idx]);
            idx += 1;
            code += 1;
        }
        code <<= 1;
    }
    if code > (1 << 17) {
        return Err("JPEG Huffman 码表溢出".into());
    }
    Ok(JpegHuff { max_bits, codes })
}

pub(crate) fn verify_clean_jpeg_strict(bytes: &[u8], expected_w: u32, expected_h: u32) -> Result<(), String> {
    if bytes.len() < 32 || bytes[0] != 0xff || bytes[1] != 0xd8 {
        return Err("JPEG 封面头部非法".into());
    }
    let mut i = 2usize;
    let mut dqt = HashSet::new();
    let mut dc_huff: HashMap<u8, JpegHuff> = HashMap::new();
    let mut ac_huff: HashMap<u8, JpegHuff> = HashMap::new();
    let mut comps: Vec<(u8, u32, u32, u8)> = Vec::new();
    let (mut dri, mut sof_marker, mut seen_sos, mut seen_eoi) = (0usize, 0u8, false, false);

    while i < bytes.len() {
        if bytes[i] != 0xff {
            return Err("JPEG 标记对齐损坏".into());
        }
        while i < bytes.len() && bytes[i] == 0xff {
            i += 1;
        }
        if i >= bytes.len() {
            return Err("JPEG 标记截断".into());
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xd9 {
            seen_eoi = true;
            break;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        if i + 2 > bytes.len() {
            return Err("JPEG 段长度截断".into());
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            return Err("JPEG 段内容截断".into());
        }
        let (s0, s1) = (i + 2, i + seg_len);
        if matches!(marker, 0xe1 | 0xec | 0xed | 0xfe) {
            return Err("歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）".into());
        }
        if (0xe2..=0xef).contains(&marker) {
            let lower = String::from_utf8_lossy(&bytes[s0..s1.min(s0 + 64)]).to_ascii_lowercase();
            if lower.contains("exif")
                || lower.contains("xap")
                || lower.contains("gps")
                || lower.contains("photoshop")
                || lower.contains("icc_profile")
            {
                return Err("歌单封面包含禁止保留的 JPEG 元数据".into());
            }
        } else if marker == 0xdb {
            let mut p = s0;
            while p < s1 {
                let (pq, tq) = (bytes[p] >> 4, bytes[p] & 0x0f);
                p += 1;
                if pq > 1 || tq > 3 {
                    return Err("JPEG DQT 参数非法".into());
                }
                let sz = if pq == 0 { 64 } else { 128 };
                if p + sz > s1 {
                    return Err("JPEG DQT 表截断".into());
                }
                dqt.insert(tq);
                p += sz;
            }
        } else if marker == 0xc4 {
            let mut p = s0;
            while p < s1 {
                if p + 17 > s1 {
                    return Err("JPEG DHT 表截断".into());
                }
                let (tc, th) = (bytes[p] >> 4, bytes[p] & 0x0f);
                p += 1;
                if tc > 1 || th > 3 {
                    return Err("JPEG DHT 标识非法".into());
                }
                let counts = &bytes[p..p + 16];
                p += 16;
                let total: usize = counts.iter().map(|&c| c as usize).sum();
                if total > 256 || p + total > s1 {
                    return Err("JPEG DHT 符号表溢出".into());
                }
                let tbl = build_huff(counts, &bytes[p..p + total])?;
                if tc == 0 { dc_huff.insert(th, tbl); } else { ac_huff.insert(th, tbl); }
                p += total;
            }
        } else if marker == 0xdd {
            if seg_len != 4 {
                return Err("JPEG DRI 段非法".into());
            }
            dri = u16::from_be_bytes([bytes[s0], bytes[s0 + 1]]) as usize;
        } else if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7) {
            if seg_len < 8 {
                return Err("JPEG SOF 过短".into());
            }
            let prec = bytes[s0];
            let h = u16::from_be_bytes([bytes[s0 + 1], bytes[s0 + 2]]) as u32;
            let w = u16::from_be_bytes([bytes[s0 + 3], bytes[s0 + 4]]) as u32;
            let nf = bytes[s0 + 5] as usize;
            if prec != 8 || w != expected_w || h != expected_h || (nf != 1 && nf != 3) || seg_len != 8 + nf * 3 {
                return Err("JPEG SOF 参数或尺寸非法".into());
            }
            comps.clear();
            for k in 0..nf {
                let (cid, hv, tq) = (bytes[s0 + 6 + k * 3], bytes[s0 + 7 + k * 3], bytes[s0 + 8 + k * 3]);
                let (hs, vs) = ((hv >> 4) as u32, (hv & 0x0f) as u32);
                if !(1..=4).contains(&hs) || !(1..=4).contains(&vs) || tq > 3 {
                    return Err("JPEG SOF 分量采样参数非法".into());
                }
                comps.push((cid, hs, vs, tq));
            }
            sof_marker = marker;
        } else if marker == 0xda {
            if sof_marker == 0 || comps.is_empty() || comps.iter().any(|c| !dqt.contains(&c.3)) {
                return Err("JPEG 缺少帧头或量化表".into());
            }
            seen_sos = true;
            if sof_marker != 0xc0 && sof_marker != 0xc1 {
                i = s1;
                while i < bytes.len() {
                    if bytes[i] != 0xff { i += 1; continue; }
                    while i < bytes.len() && bytes[i] == 0xff { i += 1; }
                    if i >= bytes.len() { return Err("JPEG 熵流意外截断".into()); }
                    let nxt = bytes[i];
                    i += 1;
                    if nxt == 0x00 || (0xd0..=0xd7).contains(&nxt) { continue; }
                    if nxt == 0xd9 { seen_eoi = true; break; }
                    i -= 2;
                    break;
                }
                if seen_eoi { break; }
                continue;
            }
            let ns = bytes[s0] as usize;
            if ns == 0 || ns > comps.len() || seg_len != 6 + ns * 2 {
                return Err("JPEG SOS 扫描头非法".into());
            }
            let mut scan_comps = Vec::with_capacity(ns);
            for k in 0..ns {
                let (cs, td_ta) = (bytes[s0 + 1 + k * 2], bytes[s0 + 2 + k * 2]);
                let comp = comps.iter().find(|c| c.0 == cs).ok_or_else(|| "JPEG SOS 分量缺失".to_owned())?;
                let dct = dc_huff.get(&(td_ta >> 4)).ok_or_else(|| "JPEG SOS DC 表缺失".to_owned())?;
                let act = ac_huff.get(&(td_ta & 0x0f)).ok_or_else(|| "JPEG SOS AC 表缺失".to_owned())?;
                let blocks = if ns == 1 { 1 } else { (comp.1 * comp.2) as usize };
                scan_comps.push((blocks, dct, act));
            }
            if bytes[s0 + 1 + ns * 2] != 0 || bytes[s0 + 2 + ns * 2] != 63 || bytes[s0 + 3 + ns * 2] != 0 {
                return Err("JPEG baseline SOS 谱参数非法".into());
            }
            let (mut pos, mut bit_buf, mut bit_cnt) = (s1, 0u8, 0u8);
            let next_bit = |pos: &mut usize, bit_buf: &mut u8, bit_cnt: &mut u8| -> Result<u32, String> {
                if *bit_cnt == 0 {
                    if *pos >= bytes.len() { return Err("JPEG 熵流意外截断".into()); }
                    let b = bytes[*pos];
                    *pos += 1;
                    if b == 0xff {
                        if *pos >= bytes.len() { return Err("JPEG 熵流填充字节截断".into()); }
                        if bytes[*pos] == 0x00 { *pos += 1; } else { return Err("JPEG 熵流提前遇到标记或像素体损坏".into()); }
                    }
                    *bit_buf = b;
                    *bit_cnt = 8;
                }
                *bit_cnt -= 1;
                Ok(((*bit_buf >> *bit_cnt) & 1) as u32)
            };
            let decode_h = |tbl: &JpegHuff, pos: &mut usize, bit_buf: &mut u8, bit_cnt: &mut u8| -> Result<u8, String> {
                let mut code = 0u32;
                for bl in 1..=tbl.max_bits {
                    code = (code << 1) | next_bit(pos, bit_buf, bit_cnt)?;
                    if let Some(&sym) = tbl.codes.get(&(((bl as u32) << 16) | code)) {
                        return Ok(sym);
                    }
                }
                Err("JPEG Huffman 熵流编码损坏".into())
            };
            let max_h = if ns == 1 { 1 } else { comps.iter().map(|c| c.1).max().unwrap_or(1) };
            let max_v = if ns == 1 { 1 } else { comps.iter().map(|c| c.2).max().unwrap_or(1) };
            let total_mcus = (expected_w.div_ceil(8 * max_h) * expected_h.div_ceil(8 * max_v)) as usize;
            let mut rst_idx = 0u8;
            for mcu in 0..total_mcus {
                for &(blocks, dct, act) in &scan_comps {
                    for _ in 0..blocks {
                        let dc_len = decode_h(dct, &mut pos, &mut bit_buf, &mut bit_cnt)?;
                        if dc_len > 11 { return Err("JPEG DC 幅度越界".into()); }
                        for _ in 0..dc_len { next_bit(&mut pos, &mut bit_buf, &mut bit_cnt)?; }
                        let mut k = 1usize;
                        while k < 64 {
                            let rs = decode_h(act, &mut pos, &mut bit_buf, &mut bit_cnt)?;
                            let (r, s) = ((rs >> 4) as usize, rs & 0x0f);
                            if s == 0 {
                                if r == 0 { break; }
                                if r == 15 {
                                    k += 16;
                                    if k > 64 { return Err("JPEG AC ZRL 越界".into()); }
                                    continue;
                                }
                                return Err("JPEG AC 保留符号非法".into());
                            }
                            if s > 10 { return Err("JPEG AC 幅度越界".into()); }
                            k += r;
                            if k >= 64 { return Err("JPEG AC 系数索引越界".into()); }
                            for _ in 0..s { next_bit(&mut pos, &mut bit_buf, &mut bit_cnt)?; }
                            k += 1;
                        }
                    }
                }
                if dri > 0 && (mcu + 1) % dri == 0 && mcu + 1 < total_mcus {
                    bit_cnt = 0;
                    while pos < bytes.len() && bytes[pos] == 0xff { pos += 1; }
                    if pos >= bytes.len() || bytes[pos] != 0xd0 + (rst_idx & 7) {
                        return Err("JPEG DRI 重启标记缺失或不匹配".into());
                    }
                    pos += 1;
                    rst_idx = rst_idx.wrapping_add(1);
                }
            }
            i = pos;
            continue;
        }
        i = s1;
    }
    if sof_marker == 0 || !seen_sos || !seen_eoi || i != bytes.len() {
        return Err("JPEG 封面截断、缺少 EOI 或存在尾随数据".into());
    }
    Ok(())
}
