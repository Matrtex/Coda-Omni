// 歌单自选封面完整资源受限解码与隐私元数据拦截（纯 TS 零依赖，兼容 Node 与浏览器同步校验）。

const FORBIDDEN_PNG_CHUNKS = new Set(['eXIf', 'tEXt', 'zTXt', 'iTXt', 'tIME', 'pCAL', 'sCAL']);
const MAX_PNG_UNCOMPRESSED_BYTES = 2 * 1024 * 1024;

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i += 1) {
    let c = i;
    for (let k = 0; k < 8; k += 1) c = (c & 1) !== 0 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array, start: number, len: number): number {
  let c = 0xffffffff;
  const end = start + len;
  for (let i = start; i < end; i += 1) c = CRC32_TABLE[(c ^ bytes[i]!) & 0xff]! ^ (c >>> 8);
  return (~c) >>> 0;
}

function adler32(bytes: Uint8Array): number {
  let a = 1;
  let b = 0;
  for (let i = 0; i < bytes.length; i += 1) {
    a = (a + bytes[i]!) % 65521;
    b = (b + a) % 65521;
  }
  return (((b << 16) | a) >>> 0);
}

function u16be(b: Uint8Array, off: number): number {
  return ((b[off]! << 8) | b[off + 1]!) >>> 0;
}

function u32be(b: Uint8Array, off: number): number {
  return (((b[off]! << 24) | (b[off + 1]! << 16) | (b[off + 2]! << 8) | b[off + 3]!) >>> 0);
}

function u32le(b: Uint8Array, off: number): number {
  return (((b[off + 3]! << 24) | (b[off + 2]! << 16) | (b[off + 1]! << 8) | b[off]!) >>> 0);
}

interface HuffTable {
  counts: Int32Array;
  symbols: Int32Array;
}

function buildHuffman(lengths: Int32Array, numSymbols: number): HuffTable {
  const counts = new Int32Array(16);
  for (let i = 0; i < numSymbols; i += 1) {
    const l = lengths[i]!;
    if (l < 0 || l > 15) throw new Error('PNG 压缩表非法');
    counts[l] = counts[l]! + 1;
  }
  const offs = new Int32Array(16);
  let total = 0;
  for (let bits = 1; bits <= 15; bits += 1) {
    offs[bits] = total;
    total += counts[bits]!;
  }
  const symbols = new Int32Array(total);
  for (let i = 0; i < numSymbols; i += 1) {
    const l = lengths[i]!;
    if (l !== 0) {
      const idx = offs[l]!;
      symbols[idx] = i;
      offs[l] = idx + 1;
    }
  }
  return { counts, symbols };
}

const FIXED_LIT = (() => {
  const lens = new Int32Array(288);
  for (let i = 0; i <= 143; i += 1) lens[i] = 8;
  for (let i = 144; i <= 255; i += 1) lens[i] = 9;
  for (let i = 256; i <= 279; i += 1) lens[i] = 7;
  for (let i = 280; i <= 287; i += 1) lens[i] = 8;
  return buildHuffman(lens, 288);
})();

const FIXED_DIST = (() => {
  const lens = new Int32Array(32);
  lens.fill(5);
  return buildHuffman(lens, 32);
})();

const LEN_BASE = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const CL_ORDER = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

function inflateZlibBounded(input: Uint8Array, maxOut: number): Uint8Array {
  if (input.length < 6) throw new Error('PNG IDAT 压缩流不完整');
  const cmf = input[0]!;
  const flg = input[1]!;
  if ((cmf & 0x0f) !== 8 || ((cmf << 8) | flg) % 31 !== 0 || (flg & 0x20) !== 0) {
    throw new Error('PNG IDAT zlib 头部非法');
  }
  let pos = 2;
  let bitBuf = 0;
  let bitCount = 0;
  const dataEnd = input.length - 4;

  const readBits = (n: number): number => {
    while (bitCount < n) {
      if (pos >= dataEnd) throw new Error('PNG 压缩数据截断');
      bitBuf |= input[pos++]! << bitCount;
      bitCount += 8;
    }
    const val = bitBuf & ((1 << n) - 1);
    bitBuf >>>= n;
    bitCount -= n;
    return val;
  };

  const decodeSym = (table: HuffTable): number => {
    let code = 0;
    let first = 0;
    let index = 0;
    for (let bits = 1; bits <= 15; bits += 1) {
      code = (code << 1) | readBits(1);
      const count = table.counts[bits]!;
      if (code - count < first) return table.symbols[index + (code - first)]!;
      index += count;
      first = (first + count) << 1;
    }
    throw new Error('PNG Huffman 编码损坏');
  };

  let cap = Math.min(Math.max(input.length * 4, 4096), maxOut);
  let out = new Uint8Array(cap);
  let outLen = 0;
  const pushByte = (byte: number) => {
    if (outLen >= maxOut) throw new Error('PNG 解压像素超出安全上限');
    if (outLen >= out.length) {
      cap = Math.min(out.length * 2, maxOut);
      const grown = new Uint8Array(cap);
      grown.set(out);
      out = grown;
    }
    out[outLen++] = byte;
  };

  let bfinal = 0;
  while (bfinal === 0) {
    bfinal = readBits(1);
    const btype = readBits(2);
    if (btype === 0) {
      bitBuf = 0;
      bitCount = 0;
      if (pos + 4 > dataEnd) throw new Error('PNG 未压缩块截断');
      const len = input[pos]! | (input[pos + 1]! << 8);
      const nlen = input[pos + 2]! | (input[pos + 3]! << 8);
      pos += 4;
      if (((len ^ 0xffff) & 0xffff) !== nlen || pos + len > dataEnd) throw new Error('PNG 未压缩块校验失败');
      for (let i = 0; i < len; i += 1) pushByte(input[pos++]!);
    } else if (btype === 1 || btype === 2) {
      let litTable = FIXED_LIT;
      let distTable = FIXED_DIST;
      if (btype === 2) {
        const hlit = readBits(5) + 257;
        const hdist = readBits(5) + 1;
        const hclen = readBits(4) + 4;
        if (hlit > 286 || hdist > 30) throw new Error('PNG 动态表头非法');
        const clLens = new Int32Array(19);
        for (let i = 0; i < hclen; i += 1) clLens[CL_ORDER[i]!] = readBits(3);
        const clTable = buildHuffman(clLens, 19);
        const combined = new Int32Array(hlit + hdist);
        let idx = 0;
        while (idx < combined.length) {
          const sym = decodeSym(clTable);
          if (sym < 16) {
            combined[idx++] = sym;
          } else {
            let repeat = 0;
            let val = 0;
            if (sym === 16) {
              if (idx === 0) throw new Error('PNG 动态表重复符号非法');
              val = combined[idx - 1]!;
              repeat = readBits(2) + 3;
            } else if (sym === 17) {
              repeat = readBits(3) + 3;
            } else {
              repeat = readBits(7) + 11;
            }
            if (idx + repeat > combined.length) throw new Error('PNG 动态表溢出');
            for (let r = 0; r < repeat; r += 1) combined[idx++] = val;
          }
        }
        litTable = buildHuffman(combined.subarray(0, hlit), hlit);
        distTable = buildHuffman(combined.subarray(hlit), hdist);
      }
      while (true) {
        const sym = decodeSym(litTable);
        if (sym < 256) {
          pushByte(sym);
        } else if (sym === 256) {
          break;
        } else {
          const li = sym - 257;
          if (li < 0 || li >= LEN_BASE.length) throw new Error('PNG 长度码非法');
          const length = LEN_BASE[li]! + (LEN_EXTRA[li]! > 0 ? readBits(LEN_EXTRA[li]!) : 0);
          const di = decodeSym(distTable);
          if (di < 0 || di >= DIST_BASE.length) throw new Error('PNG 距离码非法');
          const dist = DIST_BASE[di]! + (DIST_EXTRA[di]! > 0 ? readBits(DIST_EXTRA[di]!) : 0);
          if (dist <= 0 || dist > outLen) throw new Error('PNG 回溯距离越界');
          for (let k = 0; k < length; k += 1) pushByte(out[outLen - dist]!);
        }
      }
    } else {
      throw new Error('PNG 压缩块类型非法');
    }
  }

  const finalOut = out.subarray(0, outLen);
  const expectedAdler = u32be(input, dataEnd);
  if (adler32(finalOut) !== expectedAdler) throw new Error('PNG IDAT Adler32 校验失败');
  return finalOut;
}

function pngSamplesPerPixel(colorType: number): number {
  switch (colorType) {
    case 0: return 1;
    case 2: return 3;
    case 3: return 1;
    case 4: return 2;
    case 6: return 4;
    default: throw new Error('PNG 色彩类型非法');
  }
}

function verifyPngScanlines(raw: Uint8Array, width: number, height: number, bitDepth: number, colorType: number, interlace: number): void {
  const bppBits = pngSamplesPerPixel(colorType) * bitDepth;
  if (interlace === 0) {
    const rowBytes = 1 + Math.ceil((width * bppBits) / 8);
    if (raw.length !== rowBytes * height) throw new Error('PNG 解压像素长度与图像尺寸不符');
    for (let y = 0; y < height; y += 1) {
      if (raw[y * rowBytes]! > 4) throw new Error('PNG 扫描行过滤类型非法');
    }
    return;
  }
  if (interlace !== 1) throw new Error('PNG 交错方式非法');
  const startX = [0, 4, 0, 2, 0, 1, 0];
  const startY = [0, 0, 4, 0, 2, 0, 1];
  const stepX = [8, 8, 4, 4, 2, 2, 1];
  const stepY = [8, 8, 8, 4, 4, 2, 2];
  let offset = 0;
  for (let p = 0; p < 7; p += 1) {
    const pw = width > startX[p]! ? Math.floor((width - startX[p]! - 1) / stepX[p]!) + 1 : 0;
    const ph = height > startY[p]! ? Math.floor((height - startY[p]! - 1) / stepY[p]!) + 1 : 0;
    if (pw === 0 || ph === 0) continue;
    const rowBytes = 1 + Math.ceil((pw * bppBits) / 8);
    for (let y = 0; y < ph; y += 1) {
      if (offset >= raw.length || raw[offset]! > 4) throw new Error('PNG 交错扫描行损坏');
      offset += rowBytes;
    }
  }
  if (offset !== raw.length) throw new Error('PNG 交错解压长度与图像尺寸不符');
}

/** 完整解码并校验 PNG 封面：核对全块 CRC、拦截隐私元数据块、解压全部 IDAT 并校验扫描行。 */
export function verifyCleanPng(bytes: Uint8Array, expectedW: number, expectedH: number): void {
  if (bytes.length < 33) throw new Error('PNG 封面文件过短');
  let offset = 8;
  let seenIhdr = false;
  let seenIend = false;
  let bitDepth = 0;
  let colorType = 0;
  let interlace = 0;
  const idats: Uint8Array[] = [];
  let totalIdat = 0;

  while (offset + 12 <= bytes.length) {
    const len = u32be(bytes, offset);
    if (offset + 12 + len > bytes.length) throw new Error('PNG 数据块截断');
    const type = String.fromCharCode(bytes[offset + 4]!, bytes[offset + 5]!, bytes[offset + 6]!, bytes[offset + 7]!);
    const expectedCrc = u32be(bytes, offset + 8 + len);
    if (crc32(bytes, offset + 4, 4 + len) !== expectedCrc) {
      throw new Error(`PNG 数据块 ${type} CRC 校验失败`);
    }
    const dataStart = offset + 8;
    if (!seenIhdr) {
      if (type !== 'IHDR' || len !== 13) throw new Error('PNG 缺少合法 IHDR 头块');
      const w = u32be(bytes, dataStart);
      const h = u32be(bytes, dataStart + 4);
      if (w !== expectedW || h !== expectedH) throw new Error('PNG IHDR 尺寸与声明不符');
      bitDepth = bytes[dataStart + 8]!;
      colorType = bytes[dataStart + 9]!;
      if (bytes[dataStart + 10]! !== 0 || bytes[dataStart + 11]! !== 0) throw new Error('PNG 压缩或过滤方式非法');
      interlace = bytes[dataStart + 12]!;
      if (![1, 2, 4, 8, 16].includes(bitDepth)) throw new Error('PNG 位深非法');
      seenIhdr = true;
    } else if (FORBIDDEN_PNG_CHUNKS.has(type)) {
      throw new Error(`歌单封面包含禁止保留的 PNG 元数据块: ${type}`);
    } else if (type === 'IDAT') {
      idats.push(bytes.subarray(dataStart, dataStart + len));
      totalIdat += len;
    } else if (type === 'IEND') {
      if (len !== 0) throw new Error('PNG IEND 块非法');
      seenIend = true;
      offset += 12 + len;
      break;
    }
    offset += 12 + len;
  }
  if (!seenIhdr || !seenIend || offset !== bytes.length || totalIdat === 0) {
    throw new Error('PNG 封面结构不完整或存在尾随垃圾数据');
  }
  const merged = new Uint8Array(totalIdat);
  let cursor = 0;
  for (const part of idats) {
    merged.set(part, cursor);
    cursor += part.length;
  }
  const inflated = inflateZlibBounded(merged, MAX_PNG_UNCOMPRESSED_BYTES);
  verifyPngScanlines(inflated, expectedW, expectedH, bitDepth, colorType, interlace);
}

/** 完整校验 JPEG 封面结构、隐私元数据段（EXIF/XMP/IPTC/COM）、熵流与 EOI 完整性。 */
export function verifyCleanJpeg(bytes: Uint8Array, expectedW: number, expectedH: number): void {
  if (bytes.length < 32 || bytes[0] !== 0xff || bytes[1] !== 0xd8) {
    throw new Error('JPEG 封面头部非法');
  }
  let i = 2;
  let seenDqt = false;
  let seenDht = false;
  let seenSof = false;
  let seenSos = false;
  let seenEoi = false;
  let sofComponents = 0;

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
      if (ascii.includes('exif') || ascii.includes('xap') || ascii.includes('gps') || ascii.includes('photoshop')) {
        throw new Error('歌单封面包含禁止保留的 JPEG 元数据');
      }
    } else if (marker === 0xdb) {
      seenDqt = true;
    } else if (marker === 0xc4) {
      let p = segStart;
      while (p < segEnd) {
        if (p + 17 > segEnd) throw new Error('JPEG DHT 表截断');
        let symCount = 0;
        for (let k = 1; k <= 16; k += 1) symCount += bytes[p + k]!;
        p += 17 + symCount;
        if (p > segEnd) throw new Error('JPEG DHT 符号表溢出');
      }
      seenDht = true;
    } else if ((marker >= 0xc0 && marker <= 0xc3) || (marker >= 0xc5 && marker <= 0xc7)) {
      if (segLen < 8) throw new Error('JPEG SOF 段过短');
      const precision = bytes[segStart]!;
      const h = u16be(bytes, segStart + 1);
      const w = u16be(bytes, segStart + 3);
      sofComponents = bytes[segStart + 5]!;
      if (precision !== 8 || w !== expectedW || h !== expectedH || (sofComponents !== 1 && sofComponents !== 3)) {
        throw new Error('JPEG SOF 参数或尺寸非法');
      }
      if (segLen !== 8 + sofComponents * 3) throw new Error('JPEG SOF 通道数与段长不匹配');
      seenSof = true;
    } else if (marker === 0xda) {
      if (!seenSof || !seenDqt) throw new Error('JPEG 缺少必要编码表或帧头');
      const ns = bytes[segStart]!;
      if (ns < 1 || ns > sofComponents || segLen !== 6 + ns * 2) throw new Error('JPEG SOS 扫描头非法');
      seenSos = true;
      i = segEnd;
      let scanBytes = 0;
      while (i < bytes.length) {
        const b = bytes[i++]!;
        if (b !== 0xff) {
          scanBytes += 1;
          continue;
        }
        while (i < bytes.length && bytes[i] === 0xff) i += 1;
        if (i >= bytes.length) throw new Error('JPEG 熵流意外截断');
        const next = bytes[i++]!;
        if (next === 0x00 || (next >= 0xd0 && next <= 0xd7)) {
          scanBytes += 1;
          continue;
        }
        if (next === 0xd9) {
          seenEoi = true;
          break;
        }
        // 多扫描（如渐进式 JPEG）允许进入下一个标记段
        i -= 2;
        break;
      }
      if (scanBytes === 0) throw new Error('JPEG 图像扫描体为空');
      if (seenEoi) break;
      continue;
    }
    i = segEnd;
  }
  if (!seenSof || !seenDqt || !seenDht || !seenSos || !seenEoi || i !== bytes.length) {
    throw new Error('JPEG 封面图像体截断、缺少 EOI 或存在尾随数据');
  }
}

/** 校验 WebP 容器结构、拦截 EXIF/XMP/ICCP 元数据块并检查实际比特流负载。 */
export function verifyCleanWebp(bytes: Uint8Array, expectedW: number, expectedH: number): void {
  if (bytes.length < 30) throw new Error('WebP 封面过短');
  const riffSize = u32le(bytes, 4);
  if (riffSize + 8 !== bytes.length) throw new Error('WebP RIFF 容器长度不匹配或已截断');
  let offset = 12;
  let hasBitstream = false;
  while (offset + 8 <= bytes.length) {
    const fourcc = String.fromCharCode(bytes[offset]!, bytes[offset + 1]!, bytes[offset + 2]!, bytes[offset + 3]!);
    const size = u32le(bytes, offset + 4);
    const dataStart = offset + 8;
    const paddedEnd = dataStart + size + (size & 1);
    if (dataStart + size > bytes.length || paddedEnd > bytes.length) throw new Error('WebP 数据块截断');
    if (fourcc === 'EXIF' || fourcc === 'XMP ' || fourcc === 'ICCP') {
      throw new Error(`歌单封面包含禁止保留的 WebP 元数据块: ${fourcc.trim()}`);
    }
    if (fourcc === 'VP8 ' || fourcc === 'VP8L') {
      if (size < 10) throw new Error('WebP 图像比特流过短');
      hasBitstream = true;
    } else if (fourcc === 'VP8X') {
      if (size < 10) throw new Error('WebP VP8X 块非法');
      const flags = bytes[dataStart]!;
      if ((flags & 0x08) !== 0 || (flags & 0x04) !== 0 || (flags & 0x20) !== 0) {
        throw new Error('歌单封面 WebP 标记含 EXIF/XMP/ICC 元数据');
      }
      const w = (bytes[dataStart + 4]! | (bytes[dataStart + 5]! << 8) | (bytes[dataStart + 6]! << 16)) + 1;
      const h = (bytes[dataStart + 7]! | (bytes[dataStart + 8]! << 8) | (bytes[dataStart + 9]! << 16)) + 1;
      if (w !== expectedW || h !== expectedH) throw new Error('WebP VP8X 尺寸与声明不符');
    }
    offset = paddedEnd;
  }
  if (!hasBitstream || offset !== bytes.length) throw new Error('WebP 封面缺少有效图像流或容器损坏');
}
