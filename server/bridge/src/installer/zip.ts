// 零依赖标准 ZIP（PKZIP）解包器与打包器，用于读取与校验 .codaplugin 安装包

import zlib from 'node:zlib';
import path from 'node:path';

export interface ZipEntry {
  name: string;
  data: Buffer;
}

const EOCD_SIG = 0x06054b50;
const CEN_SIG = 0x02014b50;
const LOC_SIG = 0x04034b50;

/** 解析 ZIP 缓冲区，仅支持 Stored(0) 与 Deflate(8)，自动防御路径穿越 */
export function extractZipBuffer(buf: Buffer): ZipEntry[] {
  // 从末尾向前查找 End of Central Directory 记录
  let eocdOffset = -1;
  const minOffset = Math.max(0, buf.length - 65557);
  for (let i = buf.length - 22; i >= minOffset; i--) {
    if (buf.readUInt32LE(i) === EOCD_SIG) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset === -1) {
    throw new Error('无效的 ZIP / .codaplugin 文件（缺少中央目录结束标记）');
  }

  const totalEntries = buf.readUInt16LE(eocdOffset + 10);
  const centralDirOffset = buf.readUInt32LE(eocdOffset + 16);

  const entries: ZipEntry[] = [];
  let cursor = centralDirOffset;

  for (let i = 0; i < totalEntries; i++) {
    if (cursor + 46 > buf.length || buf.readUInt32LE(cursor) !== CEN_SIG) {
      throw new Error('ZIP 中央目录结构损坏');
    }
    const method = buf.readUInt16LE(cursor + 10);
    const compressedSize = buf.readUInt32LE(cursor + 20);
    const nameLen = buf.readUInt16LE(cursor + 28);
    const extraLen = buf.readUInt16LE(cursor + 30);
    const commentLen = buf.readUInt16LE(cursor + 32);
    const localHeaderOffset = buf.readUInt32LE(cursor + 42);

    const rawName = buf.subarray(cursor + 46, cursor + 46 + nameLen).toString('utf8');
    cursor += 46 + nameLen + extraLen + commentLen;

    // 跳过目录项与 macOS 元数据垃圾文件
    if (rawName.endsWith('/') || rawName.startsWith('__MACOSX/')) continue;

    // 路径规范化与穿越防护
    const normalized = path.posix.normalize(rawName.replace(/\\/g, '/'));
    if (normalized.startsWith('/') || normalized.startsWith('..') || normalized.includes('/../')) {
      throw new Error(`检测到不安全的压缩包路径: ${rawName}`);
    }

    if (localHeaderOffset + 30 > buf.length || buf.readUInt32LE(localHeaderOffset) !== LOC_SIG) {
      throw new Error(`文件头损坏: ${rawName}`);
    }
    const localNameLen = buf.readUInt16LE(localHeaderOffset + 26);
    const localExtraLen = buf.readUInt16LE(localHeaderOffset + 28);
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen;
    const compressed = buf.subarray(dataStart, dataStart + compressedSize);

    let data: Buffer;
    if (method === 0) {
      data = Buffer.from(compressed);
    } else if (method === 8) {
      data = zlib.inflateRawSync(compressed);
    } else {
      throw new Error(`不支持的 ZIP 压缩方式 (${method}): ${rawName}`);
    }

    entries.push({ name: normalized, data });
  }

  return entries;
}

/** 计算标准 CRC32（用于测试辅助构造 ZIP 包） */
function crc32(buf: Buffer): number {
  let crc = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    crc ^= buf[i]!;
    for (let j = 0; j < 8; j++) {
      crc = (crc >>> 1) ^ (crc & 1 ? 0xedb88320 : 0);
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

/** 创建标准 ZIP 缓冲区（主要用于测试验证 .codaplugin 安装链路） */
export function createZipBuffer(files: Array<{ name: string; data: Buffer | string }>): Buffer {
  const localParts: Buffer[] = [];
  const centralParts: Buffer[] = [];
  let offset = 0;

  for (const file of files) {
    const nameBuf = Buffer.from(file.name.replace(/\\/g, '/'), 'utf8');
    const rawBuf = typeof file.data === 'string' ? Buffer.from(file.data, 'utf8') : file.data;
    const compressed = zlib.deflateRawSync(rawBuf);
    const checksum = crc32(rawBuf);

    const loc = Buffer.alloc(30);
    loc.writeUInt32LE(LOC_SIG, 0);
    loc.writeUInt16LE(20, 4);
    loc.writeUInt16LE(0, 6);
    loc.writeUInt16LE(8, 8);
    loc.writeUInt32LE(checksum, 14);
    loc.writeUInt32LE(compressed.length, 18);
    loc.writeUInt32LE(rawBuf.length, 22);
    loc.writeUInt16LE(nameBuf.length, 26);
    loc.writeUInt16LE(0, 28);
    localParts.push(loc, nameBuf, compressed);

    const cen = Buffer.alloc(46);
    cen.writeUInt32LE(CEN_SIG, 0);
    cen.writeUInt16LE(20, 4);
    cen.writeUInt16LE(20, 6);
    cen.writeUInt16LE(0, 8);
    cen.writeUInt16LE(8, 10);
    cen.writeUInt32LE(checksum, 16);
    cen.writeUInt32LE(compressed.length, 20);
    cen.writeUInt32LE(rawBuf.length, 24);
    cen.writeUInt16LE(nameBuf.length, 28);
    cen.writeUInt32LE(offset, 42);
    centralParts.push(cen, nameBuf);

    offset += loc.length + nameBuf.length + compressed.length;
  }

  const centralBuf = Buffer.concat(centralParts);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(EOCD_SIG, 0);
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(offset, 16);

  return Buffer.concat([...localParts, centralBuf, eocd]);
}
