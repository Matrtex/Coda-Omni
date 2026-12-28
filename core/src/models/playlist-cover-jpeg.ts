// JPEG 歌单封面隐私元数据拦截与 baseline Huffman MCU 熵流完整校验（纯 TS 零依赖）。

interface JpegHuffTable {
  maxBits: number;
  codes: Map<number, number>;
}

function u16be(b: Uint8Array, off: number): number {
  return ((b[off]! << 8) | b[off + 1]!) >>> 0;
}

function buildJpegHuffTable(bytes: Uint8Array, countsOff: number, symsOff: number): JpegHuffTable {
  const codes = new Map<number, number>();
  let code = 0;
  let idx = 0;
  let maxBits = 0;
  for (let bl = 1; bl <= 16; bl += 1) {
    const cnt = bytes[countsOff + bl - 1]!;
    if (cnt > 0) maxBits = bl;
    for (let k = 0; k < cnt; k += 1) {
      codes.set((bl << 16) | code, bytes[symsOff + idx]!);
      idx += 1;
      code += 1;
    }
    code <<= 1;
  }
  if (code > (1 << 17)) throw new Error('JPEG Huffman 码表溢出');
  return { maxBits, codes };
}

/** 完整校验 JPEG 封面结构、隐私元数据段（EXIF/XMP/IPTC/COM/ICC_PROFILE）并严格解码 baseline Huffman MCU 熵流；缺少完整像素解码器时 fail-closed 拒绝。 */
export function verifyCleanJpeg(
  bytes: Uint8Array,
  expectedW: number,
  expectedH: number,
  hasPixelDecoder = false
): void {
  if (bytes.length < 32 || bytes[0] !== 0xff || bytes[1] !== 0xd8) {
    throw new Error('JPEG 封面头部非法');
  }
  let i = 2;
  const dqt = new Set<number>();
  const dcHuff = new Map<number, JpegHuffTable>();
  const acHuff = new Map<number, JpegHuffTable>();
  const comps: Array<{ id: number; h: number; v: number; tq: number }> = [];
  let dri = 0;
  let sofMarker = 0;
  let seenSos = false;
  let seenEoi = false;

  while (i < bytes.length) {
    if (bytes[i] !== 0xff) throw new Error('JPEG 标记对齐损坏');
    while (i < bytes.length && bytes[i] === 0xff) i += 1;
    if (i >= bytes.length) throw new Error('JPEG 标记截断');
    const marker = bytes[i++]!;
    if (marker === 0xd9) {
      seenEoi = true;
      break;
    }
    if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    if (i + 2 > bytes.length) throw new Error('JPEG 段长度截断');
    const segLen = u16be(bytes, i);
    if (segLen < 2 || i + segLen > bytes.length) throw new Error('JPEG 段内容截断');
    const segStart = i + 2;
    const segEnd = i + segLen;

    if (marker === 0xe1 || marker === 0xec || marker === 0xed || marker === 0xfe) {
      throw new Error('歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）');
    }
    if (marker >= 0xe2 && marker <= 0xef) {
      const ascii = String.fromCharCode(...bytes.subarray(segStart, Math.min(segEnd, segStart + 64))).toLowerCase();
      if (
        ascii.includes('exif') ||
        ascii.includes('xap') ||
        ascii.includes('gps') ||
        ascii.includes('photoshop') ||
        ascii.includes('icc_profile')
      ) {
        throw new Error('歌单封面包含禁止保留的 JPEG 元数据');
      }
    } else if (marker === 0xdb) {
      let p = segStart;
      while (p < segEnd) {
        const pq = bytes[p]! >> 4;
        const tq = bytes[p]! & 0x0f;
        p += 1;
        if ((pq !== 0 && pq !== 1) || tq > 3) throw new Error('JPEG DQT 参数非法');
        const tblBytes = pq === 0 ? 64 : 128;
        if (p + tblBytes > segEnd) throw new Error('JPEG DQT 表截断');
        dqt.add(tq);
        p += tblBytes;
      }
    } else if (marker === 0xc4) {
      let p = segStart;
      while (p < segEnd) {
        if (p + 17 > segEnd) throw new Error('JPEG DHT 表截断');
        const tc = bytes[p]! >> 4;
        const th = bytes[p]! & 0x0f;
        p += 1;
        if ((tc !== 0 && tc !== 1) || th > 3) throw new Error('JPEG DHT 表标识非法');
        let symCount = 0;
        for (let k = 0; k < 16; k += 1) symCount += bytes[p + k]!;
        if (symCount > 256 || p + 16 + symCount > segEnd) throw new Error('JPEG DHT 符号表溢出');
        const tbl = buildJpegHuffTable(bytes, p, p + 16);
        (tc === 0 ? dcHuff : acHuff).set(th, tbl);
        p += 16 + symCount;
      }
    } else if (marker === 0xdd) {
      if (segLen !== 4) throw new Error('JPEG DRI 段非法');
      dri = u16be(bytes, segStart);
    } else if ((marker >= 0xc0 && marker <= 0xc3) || (marker >= 0xc5 && marker <= 0xc7)) {
      if (segLen < 8) throw new Error('JPEG SOF 段过短');
      const precision = bytes[segStart]!;
      const h = u16be(bytes, segStart + 1);
      const w = u16be(bytes, segStart + 3);
      const nf = bytes[segStart + 5]!;
      if (precision !== 8 || w !== expectedW || h !== expectedH || (nf !== 1 && nf !== 3)) {
        throw new Error('JPEG SOF 参数或尺寸非法');
      }
      if (segLen !== 8 + nf * 3) throw new Error('JPEG SOF 通道数与段长不匹配');
      comps.length = 0;
      for (let k = 0; k < nf; k += 1) {
        const id = bytes[segStart + 6 + k * 3]!;
        const hv = bytes[segStart + 7 + k * 3]!;
        const tq = bytes[segStart + 8 + k * 3]!;
        const hs = hv >> 4;
        const vs = hv & 0x0f;
        if (hs < 1 || hs > 4 || vs < 1 || vs > 4 || tq > 3) throw new Error('JPEG SOF 采样因子非法');
        comps.push({ id, h: hs, v: vs, tq });
      }
      sofMarker = marker;
    } else if (marker === 0xda) {
      if (!sofMarker || comps.length === 0 || comps.some((c) => !dqt.has(c.tq))) {
        throw new Error('JPEG 缺少必要编码表或帧头');
      }
      if (sofMarker !== 0xc0 && sofMarker !== 0xc1) {
        if (!hasPixelDecoder) {
          throw new Error('当前纯 JS 校验环境缺少 JPEG 完整像素解码器，拒绝未解码的渐进/扩展 JPEG');
        }
        seenSos = true;
        i = segEnd;
        while (i < bytes.length) {
          if (bytes[i++]! !== 0xff) continue;
          while (i < bytes.length && bytes[i] === 0xff) i += 1;
          if (i >= bytes.length) throw new Error('JPEG 熵流意外截断');
          const nxt = bytes[i++]!;
          if (nxt === 0x00 || (nxt >= 0xd0 && nxt <= 0xd7)) continue;
          if (nxt === 0xd9) {
            seenEoi = true;
            break;
          }
          i -= 2;
          break;
        }
        if (seenEoi) break;
        continue;
      }
      const ns = bytes[segStart]!;
      if (ns < 1 || ns > comps.length || segLen !== 6 + ns * 2) throw new Error('JPEG SOS 扫描头非法');
      const scanComps: Array<{ blocks: number; dc: JpegHuffTable; ac: JpegHuffTable }> = [];
      for (let k = 0; k < ns; k += 1) {
        const cs = bytes[segStart + 1 + k * 2]!;
        const tdTa = bytes[segStart + 2 + k * 2]!;
        const comp = comps.find((c) => c.id === cs);
        const dc = dcHuff.get(tdTa >> 4);
        const ac = acHuff.get(tdTa & 0x0f);
        if (!comp || !dc || !ac) throw new Error('JPEG SOS 分量或 Huffman 表缺失');
        scanComps.push({ blocks: ns === 1 ? 1 : comp.h * comp.v, dc, ac });
      }
      const ss = bytes[segStart + 1 + ns * 2]!;
      const se = bytes[segStart + 2 + ns * 2]!;
      const ahal = bytes[segStart + 3 + ns * 2]!;
      if (ss !== 0 || se !== 63 || ahal !== 0) throw new Error('JPEG baseline SOS 谱参数非法');
      seenSos = true;
      let pos = segEnd;
      let bitBuf = 0;
      let bitCnt = 0;
      const nextBit = (): number => {
        if (bitCnt === 0) {
          if (pos >= bytes.length) throw new Error('JPEG 熵流意外截断');
          const b = bytes[pos++]!;
          if (b === 0xff) {
            if (pos >= bytes.length) throw new Error('JPEG 熵流填充字节截断');
            if (bytes[pos] === 0x00) {
              pos += 1;
            } else {
              throw new Error('JPEG 熵流提前遇到标记或像素体损坏');
            }
          }
          bitBuf = b;
          bitCnt = 8;
        }
        bitCnt -= 1;
        return (bitBuf >>> bitCnt) & 1;
      };
      const decodeHuff = (tbl: JpegHuffTable): number => {
        let code = 0;
        for (let bl = 1; bl <= tbl.maxBits; bl += 1) {
          code = (code << 1) | nextBit();
          const sym = tbl.codes.get((bl << 16) | code);
          if (sym !== undefined) return sym;
        }
        throw new Error('JPEG Huffman 熵流编码损坏');
      };
      const maxH = ns === 1 ? 1 : Math.max(...comps.map((c) => c.h));
      const maxV = ns === 1 ? 1 : Math.max(...comps.map((c) => c.v));
      const totalMcus = Math.ceil(expectedW / (8 * maxH)) * Math.ceil(expectedH / (8 * maxV));
      let rstIdx = 0;
      for (let mcu = 0; mcu < totalMcus; mcu += 1) {
        for (const sc of scanComps) {
          for (let b = 0; b < sc.blocks; b += 1) {
            const dcLen = decodeHuff(sc.dc);
            if (dcLen > 11) throw new Error('JPEG DC 幅度越界');
            for (let z = 0; z < dcLen; z += 1) nextBit();
            let k = 1;
            while (k < 64) {
              const rs = decodeHuff(sc.ac);
              const r = rs >>> 4;
              const s = rs & 0x0f;
              if (s === 0) {
                if (r === 0) break;
                if (r === 15) {
                  k += 16;
                  if (k > 64) throw new Error('JPEG AC ZRL 越界');
                  continue;
                }
                throw new Error('JPEG AC 保留符号非法');
              }
              if (s > 10) throw new Error('JPEG AC 幅度越界');
              k += r;
              if (k >= 64) throw new Error('JPEG AC 系数索引越界');
              for (let z = 0; z < s; z += 1) nextBit();
              k += 1;
            }
          }
        }
        if (dri > 0 && (mcu + 1) % dri === 0 && mcu + 1 < totalMcus) {
          bitCnt = 0;
          while (pos < bytes.length && bytes[pos] === 0xff) pos += 1;
          if (pos >= bytes.length || bytes[pos] !== 0xd0 + (rstIdx & 7)) {
            throw new Error('JPEG DRI 重启标记缺失或不匹配');
          }
          pos += 1;
          rstIdx += 1;
        }
      }
      bitCnt = 0;
      i = pos;
      continue;
    }
    i = segEnd;
  }
  if (!sofMarker || !seenSos || !seenEoi || i !== bytes.length) {
    throw new Error('JPEG 封面图像体截断、缺少 EOI 或存在尾随数据');
  }
  if (!hasPixelDecoder) {
    throw new Error('当前纯 JS 校验环境缺少 JPEG 完整像素解码器，拒绝仅凭熵校验接受 JPEG 封面');
  }
}
