// Android 共享歌单自选封面（coverImage）模型与完整解码/隐私元数据校验：单图 <=128 KiB、总量 <=4 MiB。
package dev.codaomni.shared

import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.Base64
import java.util.Locale
import java.util.zip.CRC32
import java.util.zip.Inflater

data class PlaylistCoverImage(
    val mimeType: String,
    val width: Int,
    val height: Int,
    val dataBase64: String,
)

object PlaylistCoverValidator {
    const val MAX_DIMENSION = 512
    const val MAX_BYTES = 128 * 1024
    const val TOTAL_MAX_BYTES = 4 * 1024 * 1024
    private const val MAX_PNG_UNCOMPRESSED = 2 * 1024 * 1024

    private val ALLOWED_MIMES = setOf("image/jpeg", "image/png", "image/webp")
    private val FORBIDDEN_PNG_CHUNKS = setOf("eXIf", "iCCP", "tEXt", "zTXt", "iTXt", "tIME", "pCAL", "sCAL")
    private val BASE64_REGEX = Regex("^[A-Za-z0-9+/]+={0,2}$")

    fun decodeBase64Strict(raw: String): ByteArray {
        require(raw.isNotEmpty() && raw.length % 4 == 0 && BASE64_REGEX.matches(raw)) {
            "歌单封面 dataBase64 编码非法"
        }
        val pad = when {
            raw.endsWith("==") -> 2
            raw.endsWith("=") -> 1
            else -> 0
        }
        val est = (raw.length / 4) * 3 - pad
        require(est in 1..MAX_BYTES) { "单张歌单封面体积超出限制（最大 128 KiB）" }
        val bytes = try {
            Base64.getDecoder().decode(raw)
        } catch (_: IllegalArgumentException) {
            throw IllegalArgumentException("歌单封面 Base64 解码失败")
        }
        require(bytes.size == est && bytes.size <= MAX_BYTES) { "歌单封面 Base64 字节长度不一致" }
        return bytes
    }

    private fun u8(b: ByteArray, i: Int): Int = b[i].toInt() and 0xFF
    private fun u16BE(b: ByteArray, i: Int): Int = (u8(b, i) shl 8) or u8(b, i + 1)
    private fun u32BE(b: ByteArray, i: Int): Int =
        (u8(b, i) shl 24) or (u8(b, i + 1) shl 16) or (u8(b, i + 2) shl 8) or u8(b, i + 3)
    private fun u16LE(b: ByteArray, i: Int): Int = u8(b, i) or (u8(b, i + 1) shl 8)
    private fun u24LE(b: ByteArray, i: Int): Int = u8(b, i) or (u8(b, i + 1) shl 8) or (u8(b, i + 2) shl 16)
    private fun u32LE(b: ByteArray, i: Int): Long =
        u8(b, i).toLong() or (u8(b, i + 1).toLong() shl 8) or (u8(b, i + 2).toLong() shl 16) or (u8(b, i + 3).toLong() shl 24)

    fun probeImageDimensions(bytes: ByteArray, mimeType: String): Pair<Int, Int>? = when (mimeType) {
        "image/png" -> {
            if (bytes.size < 24 ||
                u8(bytes, 0) != 0x89 || u8(bytes, 1) != 0x50 || u8(bytes, 2) != 0x4E || u8(bytes, 3) != 0x47 ||
                u8(bytes, 4) != 0x0D || u8(bytes, 5) != 0x0A || u8(bytes, 6) != 0x1A || u8(bytes, 7) != 0x0A ||
                u8(bytes, 12) != 0x49 || u8(bytes, 13) != 0x48 || u8(bytes, 14) != 0x44 || u8(bytes, 15) != 0x52
            ) null else {
                val w = u32BE(bytes, 16)
                val h = u32BE(bytes, 20)
                if (w > 0 && h > 0) w to h else null
            }
        }
        "image/jpeg" -> {
            if (bytes.size < 4 || u8(bytes, 0) != 0xFF || u8(bytes, 1) != 0xD8) null else {
                var i = 2
                var found: Pair<Int, Int>? = null
                while (i + 3 < bytes.size) {
                    if (u8(bytes, i) != 0xFF) break
                    while (i < bytes.size && u8(bytes, i) == 0xFF) i++
                    if (i >= bytes.size) break
                    val marker = u8(bytes, i++)
                    if (marker == 0xD9 || marker == 0xDA) break
                    if (marker == 0x01 || marker in 0xD0..0xD7) continue
                    if (i + 2 > bytes.size) break
                    val segLen = u16BE(bytes, i)
                    if (segLen < 2 || i + segLen > bytes.size) break
                    if (marker in 0xC0..0xC3 || marker in 0xC5..0xC7 || marker in 0xC9..0xCB || marker in 0xCD..0xCF) {
                        if (segLen >= 7) {
                            val h = u16BE(bytes, i + 3)
                            val w = u16BE(bytes, i + 5)
                            if (w > 0 && h > 0) found = w to h
                        }
                        break
                    }
                    i += segLen
                }
                found
            }
        }
        "image/webp" -> {
            if (bytes.size < 30 ||
                u8(bytes, 0) != 0x52 || u8(bytes, 1) != 0x49 || u8(bytes, 2) != 0x46 || u8(bytes, 3) != 0x46 ||
                u8(bytes, 8) != 0x57 || u8(bytes, 9) != 0x45 || u8(bytes, 10) != 0x42 || u8(bytes, 11) != 0x50
            ) null else {
                val chunk = String(bytes, 12, 4, Charsets.US_ASCII)
                when {
                    chunk == "VP8X" && bytes.size >= 30 -> (u24LE(bytes, 24) + 1) to (u24LE(bytes, 27) + 1)
                    chunk == "VP8 " && bytes.size >= 30 && u8(bytes, 23) == 0x9D && u8(bytes, 24) == 0x01 && u8(bytes, 25) == 0x2A ->
                        (u16LE(bytes, 26) and 0x3FFF) to (u16LE(bytes, 28) and 0x3FFF)
                    chunk == "VP8L" && bytes.size >= 25 && u8(bytes, 20) == 0x2F -> {
                        val b0 = u8(bytes, 21)
                        val b1 = u8(bytes, 22)
                        val b2 = u8(bytes, 23)
                        val b3 = u8(bytes, 24)
                        (1 + (((b1 and 0x3F) shl 8) or b0)) to (1 + (((b3 and 0x0F) shl 10) or (b2 shl 2) or ((b1 and 0xC0) ushr 6)))
                    }
                    else -> null
                }
            }
        }
        else -> null
    }

    private fun verifyCleanPng(bytes: ByteArray, expectedW: Int, expectedH: Int) {
        require(bytes.size >= 33) { "PNG 封面文件过短" }
        var off = 8
        var seenIhdr = false
        var seenIend = false
        var bitDepth = 0
        var colorType = 0
        var interlace = 0
        val idatOut = java.io.ByteArrayOutputStream()
        while (off + 12 <= bytes.size) {
            val len = u32BE(bytes, off)
            require(len >= 0 && off + 12L + len <= bytes.size) { "PNG 数据块截断" }
            val type = String(bytes, off + 4, 4, Charsets.US_ASCII)
            val crc = CRC32().apply { update(bytes, off + 4, 4 + len) }.value.toInt()
            require(crc == u32BE(bytes, off + 8 + len)) { "PNG 数据块 $type CRC 校验失败" }
            val dataStart = off + 8
            if (!seenIhdr) {
                require(type == "IHDR" && len == 13) { "PNG 缺少合法 IHDR" }
                require(u32BE(bytes, dataStart) == expectedW && u32BE(bytes, dataStart + 4) == expectedH) { "PNG 尺寸不符" }
                bitDepth = u8(bytes, dataStart + 8)
                colorType = u8(bytes, dataStart + 9)
                require(u8(bytes, dataStart + 10) == 0 && u8(bytes, dataStart + 11) == 0) { "PNG 压缩方式非法" }
                interlace = u8(bytes, dataStart + 12)
                seenIhdr = true
            } else if (type in FORBIDDEN_PNG_CHUNKS) {
                throw IllegalArgumentException("歌单封面包含禁止保留的 PNG 隐私元数据块: $type")
            } else if (type == "IDAT") {
                idatOut.write(bytes, dataStart, len)
            } else if (type == "IEND") {
                require(len == 0) { "PNG IEND 非法" }
                seenIend = true
                off += 12
                break
            }
            off += 12 + len
        }
        require(seenIhdr && seenIend && off == bytes.size && idatOut.size() > 0) { "PNG 结构不完整或存在尾随数据" }
        val inflater = Inflater()
        val raw = java.io.ByteArrayOutputStream()
        try {
            inflater.setInput(idatOut.toByteArray())
            val buf = ByteArray(8192)
            while (!inflater.finished()) {
                val n = inflater.inflate(buf)
                if (n == 0) {
                    require(!inflater.needsInput() && !inflater.needsDictionary()) { "PNG IDAT 压缩流损坏或截断" }
                } else {
                    require(raw.size() + n <= MAX_PNG_UNCOMPRESSED) { "PNG 解压像素超出安全上限" }
                    raw.write(buf, 0, n)
                }
            }
        } finally {
            inflater.end()
        }
        val pixels = raw.toByteArray()
        val spp = when (colorType) { 0, 3 -> 1; 2 -> 3; 4 -> 2; 6 -> 4; else -> error("PNG 色彩类型非法") }
        val bppBits = spp * bitDepth
        if (interlace == 0) {
            val rowBytes = 1 + (expectedW * bppBits + 7) / 8
            require(pixels.size == rowBytes * expectedH) { "PNG 解压像素长度与尺寸不符" }
            for (y in 0 until expectedH) require(u8(pixels, y * rowBytes) <= 4) { "PNG 扫描行过滤类型非法" }
        } else {
            require(interlace == 1) { "PNG 交错类型非法" }
        }
    }

    private class JpegHuffTable(val maxBits: Int, val codes: HashMap<Int, Int>)

    private fun buildJpegHuffTable(bytes: ByteArray, countsOff: Int, symsOff: Int): JpegHuffTable {
        val codes = HashMap<Int, Int>(256)
        var code = 0
        var idx = 0
        var maxBits = 0
        for (bl in 1..16) {
            val cnt = u8(bytes, countsOff + bl - 1)
            if (cnt > 0) maxBits = bl
            repeat(cnt) {
                codes[(bl shl 16) or code] = u8(bytes, symsOff + idx)
                idx++
                code++
            }
            code = code shl 1
        }
        require(code <= (1 shl 17)) { "JPEG Huffman 码表溢出" }
        return JpegHuffTable(maxBits, codes)
    }

    private fun verifyCleanJpeg(bytes: ByteArray, expectedW: Int, expectedH: Int) {
        require(bytes.size >= 32 && u8(bytes, 0) == 0xFF && u8(bytes, 1) == 0xD8) { "JPEG 封面头部非法" }
        var i = 2
        val dqt = HashSet<Int>()
        val dcHuff = HashMap<Int, JpegHuffTable>()
        val acHuff = HashMap<Int, JpegHuffTable>()
        val comps = ArrayList<IntArray>(3) // [id, h, v, tq]
        var dri = 0
        var sofMarker = 0
        var seenSos = false
        var seenEoi = false
        while (i < bytes.size) {
            require(u8(bytes, i) == 0xFF) { "JPEG 标记对齐损坏" }
            while (i < bytes.size && u8(bytes, i) == 0xFF) i++
            require(i < bytes.size) { "JPEG 标记截断" }
            val marker = u8(bytes, i++)
            if (marker == 0xD9) { seenEoi = true; break }
            if (marker == 0x01 || marker in 0xD0..0xD7) continue
            require(i + 2 <= bytes.size) { "JPEG 段长度截断" }
            val segLen = u16BE(bytes, i)
            require(segLen >= 2 && i + segLen <= bytes.size) { "JPEG 段内容截断" }
            val s0 = i + 2
            val s1 = i + segLen
            if (marker == 0xE1 || marker == 0xEC || marker == 0xED || marker == 0xFE) {
                throw IllegalArgumentException("歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）")
            }
            if (marker in 0xE2..0xEF) {
                val head = String(bytes, s0, minOf(64, segLen - 2), Charsets.ISO_8859_1).lowercase(Locale.US)
                require("exif" !in head && "xap" !in head && "gps" !in head && "photoshop" !in head && "icc_profile" !in head) {
                    "歌单封面包含禁止保留的 JPEG 元数据"
                }
            } else if (marker == 0xDB) {
                var p = s0
                while (p < s1) {
                    val pq = u8(bytes, p) ushr 4
                    val tq = u8(bytes, p) and 0x0F
                    p++
                    require((pq == 0 || pq == 1) && tq <= 3) { "JPEG DQT 参数非法" }
                    val sz = if (pq == 0) 64 else 128
                    require(p + sz <= s1) { "JPEG DQT 表截断" }
                    dqt.add(tq)
                    p += sz
                }
            } else if (marker == 0xC4) {
                var p = s0
                while (p < s1) {
                    require(p + 17 <= s1) { "JPEG DHT 表截断" }
                    val tc = u8(bytes, p) ushr 4
                    val th = u8(bytes, p) and 0x0F
                    p++
                    require((tc == 0 || tc == 1) && th <= 3) { "JPEG DHT 标识非法" }
                    var total = 0
                    for (k in 0 until 16) total += u8(bytes, p + k)
                    require(total <= 256 && p + 16 + total <= s1) { "JPEG DHT 符号表溢出" }
                    val tbl = buildJpegHuffTable(bytes, p, p + 16)
                    if (tc == 0) dcHuff[th] = tbl else acHuff[th] = tbl
                    p += 16 + total
                }
            } else if (marker == 0xDD) {
                require(segLen == 4) { "JPEG DRI 段非法" }
                dri = u16BE(bytes, s0)
            } else if (marker in 0xC0..0xC3 || marker in 0xC5..0xC7) {
                require(segLen >= 8) { "JPEG SOF 过短" }
                val prec = u8(bytes, s0)
                val h = u16BE(bytes, s0 + 1)
                val w = u16BE(bytes, s0 + 3)
                val nf = u8(bytes, s0 + 5)
                require(prec == 8 && w == expectedW && h == expectedH && (nf == 1 || nf == 3) && segLen == 8 + nf * 3) {
                    "JPEG SOF 参数或尺寸非法"
                }
                comps.clear()
                for (k in 0 until nf) {
                    val cid = u8(bytes, s0 + 6 + k * 3)
                    val hv = u8(bytes, s0 + 7 + k * 3)
                    val tq = u8(bytes, s0 + 8 + k * 3)
                    val hs = hv ushr 4
                    val vs = hv and 0x0F
                    require(hs in 1..4 && vs in 1..4 && tq <= 3) { "JPEG SOF 分量采样参数非法" }
                    comps.add(intArrayOf(cid, hs, vs, tq))
                }
                sofMarker = marker
            } else if (marker == 0xDA) {
                require(sofMarker != 0 && comps.isNotEmpty() && comps.all { it[3] in dqt }) { "JPEG 缺少帧头或量化表" }
                seenSos = true
                if (sofMarker != 0xC0 && sofMarker != 0xC1) {
                    i = s1
                    while (i < bytes.size) {
                        if (u8(bytes, i++) != 0xFF) continue
                        while (i < bytes.size && u8(bytes, i) == 0xFF) i++
                        require(i < bytes.size) { "JPEG 熵流意外截断" }
                        val nxt = u8(bytes, i++)
                        if (nxt == 0x00 || nxt in 0xD0..0xD7) continue
                        if (nxt == 0xD9) { seenEoi = true; break }
                        i -= 2
                        break
                    }
                    if (seenEoi) break
                    continue
                }
                val ns = u8(bytes, s0)
                require(ns in 1..comps.size && segLen == 6 + ns * 2) { "JPEG SOS 扫描头非法" }
                val scanBlocks = IntArray(ns)
                val scanDc = ArrayList<JpegHuffTable>(ns)
                val scanAc = ArrayList<JpegHuffTable>(ns)
                for (k in 0 until ns) {
                    val cs = u8(bytes, s0 + 1 + k * 2)
                    val tdTa = u8(bytes, s0 + 2 + k * 2)
                    val comp = comps.firstOrNull { it[0] == cs } ?: error("JPEG SOS 分量缺失")
                    scanDc.add(dcHuff[tdTa ushr 4] ?: error("JPEG SOS DC 表缺失"))
                    scanAc.add(acHuff[tdTa and 0x0F] ?: error("JPEG SOS AC 表缺失"))
                    scanBlocks[k] = if (ns == 1) 1 else comp[1] * comp[2]
                }
                require(u8(bytes, s0 + 1 + ns * 2) == 0 && u8(bytes, s0 + 2 + ns * 2) == 63 && u8(bytes, s0 + 3 + ns * 2) == 0) {
                    "JPEG baseline SOS 谱参数非法"
                }
                var pos = s1
                var bitBuf = 0
                var bitCnt = 0
                fun nextBit(): Int {
                    if (bitCnt == 0) {
                        require(pos < bytes.size) { "JPEG 熵流意外截断" }
                        val b = u8(bytes, pos++)
                        if (b == 0xFF) {
                            require(pos < bytes.size) { "JPEG 熵流填充字节截断" }
                            if (u8(bytes, pos) == 0x00) pos++ else throw IllegalArgumentException("JPEG 熵流提前遇到标记或像素体损坏")
                        }
                        bitBuf = b
                        bitCnt = 8
                    }
                    bitCnt--
                    return (bitBuf ushr bitCnt) and 1
                }
                fun decodeHuff(tbl: JpegHuffTable): Int {
                    var code = 0
                    for (bl in 1..tbl.maxBits) {
                        code = (code shl 1) or nextBit()
                        val sym = tbl.codes[(bl shl 16) or code]
                        if (sym != null) return sym
                    }
                    throw IllegalArgumentException("JPEG Huffman 熵流编码损坏")
                }
                val maxH = if (ns == 1) 1 else comps.maxOf { it[1] }
                val maxV = if (ns == 1) 1 else comps.maxOf { it[2] }
                val totalMcus = ((expectedW + 8 * maxH - 1) / (8 * maxH)) * ((expectedH + 8 * maxV - 1) / (8 * maxV))
                var rstIdx = 0
                for (mcu in 0 until totalMcus) {
                    for (c in 0 until ns) {
                        val dct = scanDc[c]
                        val act = scanAc[c]
                        repeat(scanBlocks[c]) {
                            val dcLen = decodeHuff(dct)
                            require(dcLen <= 11) { "JPEG DC 幅度越界" }
                            repeat(dcLen) { nextBit() }
                            var k = 1
                            while (k < 64) {
                                val rs = decodeHuff(act)
                                val r = rs ushr 4
                                val s = rs and 0x0F
                                if (s == 0) {
                                    if (r == 0) break
                                    if (r == 15) {
                                        k += 16
                                        require(k <= 64) { "JPEG AC ZRL 越界" }
                                        continue
                                    }
                                    throw IllegalArgumentException("JPEG AC 保留符号非法")
                                }
                                require(s <= 10) { "JPEG AC 幅度越界" }
                                k += r
                                require(k < 64) { "JPEG AC 系数索引越界" }
                                repeat(s) { nextBit() }
                                k++
                            }
                        }
                    }
                    if (dri > 0 && (mcu + 1) % dri == 0 && mcu + 1 < totalMcus) {
                        bitCnt = 0
                        while (pos < bytes.size && u8(bytes, pos) == 0xFF) pos++
                        require(pos < bytes.size && u8(bytes, pos) == 0xD0 + (rstIdx and 7)) { "JPEG DRI 重启标记缺失或不匹配" }
                        pos++
                        rstIdx++
                    }
                }
                bitCnt = 0
                i = pos
                continue
            }
            i = s1
        }
        require(sofMarker != 0 && seenSos && seenEoi && i == bytes.size) {
            "JPEG 封面截断、缺少 EOI 或存在尾随数据"
        }
    }

    private fun verifyCleanWebp(bytes: ByteArray, expectedW: Int, expectedH: Int) {
        require(bytes.size >= 30 && u32LE(bytes, 4) + 8L == bytes.size.toLong()) { "WebP 容器长度不匹配" }
        var off = 12
        var hasBitstream = false
        while (off + 8 <= bytes.size) {
            val fourcc = String(bytes, off, 4, Charsets.US_ASCII)
            val sz = u32LE(bytes, off + 4).toInt()
            val end = off + 8 + sz + (sz and 1)
            require(sz >= 0 && off + 8L + sz <= bytes.size && end <= bytes.size) { "WebP 数据块截断" }
            require(fourcc != "EXIF" && fourcc != "XMP " && fourcc != "ICCP") {
                "歌单封面包含禁止保留的 WebP 元数据块: ${fourcc.trim()}"
            }
            if (fourcc == "VP8 " || fourcc == "VP8L") hasBitstream = true
            if (fourcc == "VP8X") {
                require(sz >= 10 && (u8(bytes, off + 8) and 0x2C) == 0) { "WebP VP8X 包含禁止保留的元数据标记" }
                require(u24LE(bytes, off + 12) + 1 == expectedW && u24LE(bytes, off + 15) + 1 == expectedH) {
                    "WebP VP8X 尺寸与声明不符"
                }
            }
            off = end
        }
        require(hasBitstream && off == bytes.size) { "WebP 封面缺少有效图像流" }
    }

    private fun verifyPlatformPixelDecode(bytes: ByteArray, expectedW: Int, expectedH: Int) {
        // Android 运行时使用 BitmapFactory 完整解码；纯 JVM 单测回退 javax.imageio.ImageIO 完整解码。
        try {
            val bfClass = Class.forName("android.graphics.BitmapFactory")
            val decode = bfClass.getMethod("decodeByteArray", ByteArray::class.java, Int::class.javaPrimitiveType, Int::class.javaPrimitiveType)
            val bmp = decode.invoke(null, bytes, 0, bytes.size)
            if (bmp != null) {
                val w = bmp.javaClass.getMethod("getWidth").invoke(bmp) as Int
                val h = bmp.javaClass.getMethod("getHeight").invoke(bmp) as Int
                runCatching { bmp.javaClass.getMethod("recycle").invoke(bmp) }
                require(w == expectedW && h == expectedH) { "歌单封面解码像素尺寸与声明不符" }
                return
            }
            throw IllegalArgumentException("歌单封面图像体损坏，BitmapFactory 解码失败")
        } catch (e: java.lang.reflect.InvocationTargetException) {
            val cause = e.targetException
            if (cause is RuntimeException && cause.message?.contains("not mocked", true) == true) {
                // 纯 JVM 单元测试环境继续走 ImageIO 完整解码。
            } else {
                throw IllegalArgumentException("歌单封面图像体损坏，完整解码失败", cause)
            }
        } catch (_: ClassNotFoundException) {
            // 纯 JVM 环境继续走 ImageIO。
        }
        // 纯 JVM 环境回退 javax.imageio.ImageIO 完整解码，严格 fail-closed：缺失解码器、返回 null 或抛错一律拒绝。
        val img = try {
            val imageIo = Class.forName("javax.imageio.ImageIO")
            val readMethod = imageIo.getMethod("read", java.io.InputStream::class.java)
            readMethod.invoke(null, ByteArrayInputStream(bytes))
        } catch (e: java.lang.reflect.InvocationTargetException) {
            throw IllegalArgumentException("歌单封面图像体损坏，ImageIO 完整解码失败", e.targetException)
        } catch (e: Throwable) {
            throw IllegalArgumentException("当前运行环境缺少图像像素解码器，拒绝仅凭结构接受封面", e)
        }
        require(img != null) { "歌单封面解码器返回空结果或当前运行环境不支持该格式完整解码" }
        val w = img.javaClass.getMethod("getWidth").invoke(img) as Int
        val h = img.javaClass.getMethod("getHeight").invoke(img) as Int
        require(w == expectedW && h == expectedH) { "歌单封面 JVM 解码尺寸与声明不符" }
    }

    fun validate(cover: PlaylistCoverImage): Pair<PlaylistCoverImage, Int> {
        val mime = cover.mimeType.trim().lowercase(Locale.US)
        require(mime in ALLOWED_MIMES) { "不支持的歌单封面类型: ${cover.mimeType}" }
        require(cover.width in 1..MAX_DIMENSION && cover.height in 1..MAX_DIMENSION) {
            "歌单封面尺寸超出 1–512 像素限制"
        }
        val bytes = decodeBase64Strict(cover.dataBase64)
        val (pw, ph) = probeImageDimensions(bytes, mime)
            ?: throw IllegalArgumentException("歌单封面图片数据损坏或与声明的 mimeType 不符")
        require(pw == cover.width && ph == cover.height) {
            "歌单封面声明尺寸 (${cover.width}x${cover.height}) 与实际尺寸 (${pw}x${ph}) 不符"
        }
        when (mime) {
            "image/png" -> verifyCleanPng(bytes, cover.width, cover.height)
            "image/jpeg" -> verifyCleanJpeg(bytes, cover.width, cover.height)
            else -> verifyCleanWebp(bytes, cover.width, cover.height)
        }
        verifyPlatformPixelDecode(bytes, cover.width, cover.height)
        return cover.copy(mimeType = mime) to bytes.size
    }

    fun validateJson(raw: Any?): Pair<PlaylistCoverImage, Int> {
        require(raw is JSONObject) { "歌单 coverImage 必须为对象" }
        val norm = JSONObject()
        raw.keys().forEach { k ->
            val camel = k.replaceFirstChar { it.lowercase(Locale.US) }
            if (!norm.has(camel)) norm.put(camel, raw.get(k))
        }
        norm.keys().forEach { k ->
            require(k == "mimeType" || k == "width" || k == "height" || k == "dataBase64") {
                "歌单 coverImage 包含非法额外字段: $k"
            }
        }
        val mime = norm.opt("mimeType") as? String ?: error("歌单封面缺少 mimeType")
        val wObj = norm.opt("width")
        val hObj = norm.opt("height")
        require((wObj is Int || wObj is Long) && (hObj is Int || hObj is Long)) {
            "歌单封面 width/height 必须为整数"
        }
        val b64 = norm.opt("dataBase64") as? String ?: error("歌单封面缺少 dataBase64")
        return validate(
            PlaylistCoverImage(
                mimeType = mime,
                width = (wObj as Number).toInt(),
                height = (hObj as Number).toInt(),
                dataBase64 = b64,
            ),
        )
    }

    fun toJson(cover: PlaylistCoverImage): JSONObject = JSONObject()
        .put("mimeType", cover.mimeType)
        .put("width", cover.width)
        .put("height", cover.height)
        .put("dataBase64", cover.dataBase64)
}
