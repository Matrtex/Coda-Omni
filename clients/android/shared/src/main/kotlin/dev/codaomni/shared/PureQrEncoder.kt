// 纯 Kotlin 零依赖 ISO/IEC 18004 二维码矩阵编码器（Byte 模式，支持 Version 1–10 覆盖各类扫码授权 URL）。

package dev.codaomni.shared

object PureQrEncoder {
    private val DATA_CODEWORDS_L = intArrayOf(0, 19, 34, 55, 80, 108, 136, 156, 194, 232, 274)
    private val EC_PER_BLOCK_L = intArrayOf(0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18)
    private val BLOCKS_L = intArrayOf(0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4)
    private val ALIGN_POSITIONS: Array<IntArray> = arrayOf(
        intArrayOf(),
        intArrayOf(),
        intArrayOf(6, 18),
        intArrayOf(6, 22),
        intArrayOf(6, 26),
        intArrayOf(6, 30),
        intArrayOf(6, 34),
        intArrayOf(6, 22, 38),
        intArrayOf(6, 24, 42),
        intArrayOf(6, 26, 46),
        intArrayOf(6, 28, 50),
    )

    private val GF_EXP = IntArray(512)
    private val GF_LOG = IntArray(256)

    init {
        var x = 1
        for (i in 0 until 255) {
            GF_EXP[i] = x
            GF_LOG[x] = i
            x = x shl 1
            if (x and 0x100 != 0) x = x xor 0x11D
        }
        for (i in 255 until 512) {
            GF_EXP[i] = GF_EXP[i - 255]
        }
    }

    /** 将任意 UTF-8 文本/URL 编码为带 4 模块静区的正方形布尔矩阵（true 为深色模块）。 */
    fun encode(text: String, quietZone: Int = 4): Array<BooleanArray>? {
        val dataBytes = text.toByteArray(Charsets.UTF_8)
        if (dataBytes.isEmpty()) return null
        val version = selectVersion(dataBytes.size) ?: return null
        val size = version * 4 + 17
        val codewords = buildCodewords(version, dataBytes)

        val modules = Array(size) { BooleanArray(size) }
        val isFunction = Array(size) { BooleanArray(size) }

        drawFunctionPatterns(version, size, modules, isFunction)
        drawCodewords(size, modules, isFunction, codewords)

        var bestMask = 0
        var bestPenalty = Int.MAX_VALUE
        for (mask in 0..7) {
            val candidate = Array(size) { r -> modules[r].clone() }
            applyMask(size, candidate, isFunction, mask)
            drawFormatBits(size, candidate, isFunction, mask)
            val p = computePenalty(size, candidate)
            if (p < bestPenalty) {
                bestPenalty = p
                bestMask = mask
            }
        }
        applyMask(size, modules, isFunction, bestMask)
        drawFormatBits(size, modules, isFunction, bestMask)

        if (quietZone <= 0) return modules
        val outSize = size + quietZone * 2
        val padded = Array(outSize) { BooleanArray(outSize) }
        for (y in 0 until size) {
            for (x in 0 until size) {
                padded[y + quietZone][x + quietZone] = modules[y][x]
            }
        }
        return padded
    }

    private fun selectVersion(byteLen: Int): Int? {
        for (v in 1..10) {
            val countBits = if (v <= 9) 8 else 16
            val totalBits = 4 + countBits + byteLen * 8
            if ((totalBits + 7) / 8 <= DATA_CODEWORDS_L[v]) return v
        }
        return null
    }

    private fun buildCodewords(version: Int, dataBytes: ByteArray): ByteArray {
        val dataCap = DATA_CODEWORDS_L[version]
        val bits = BitBuffer()
        bits.append(0b0100, 4) // Byte mode
        bits.append(dataBytes.size, if (version <= 9) 8 else 16)
        for (b in dataBytes) bits.append(b.toInt() and 0xFF, 8)
        val terminator = minOf(4, dataCap * 8 - bits.bitLength)
        if (terminator > 0) bits.append(0, terminator)
        while (bits.bitLength % 8 != 0) bits.append(0, 1)
        var padToggle = true
        while (bits.bitLength < dataCap * 8) {
            bits.append(if (padToggle) 0xEC else 0x11, 8)
            padToggle = !padToggle
        }
        val rawData = bits.toByteArray()

        val numBlocks = BLOCKS_L[version]
        val ecLen = EC_PER_BLOCK_L[version]
        val shortBlockDataLen = dataCap / numBlocks
        val numLongBlocks = dataCap % numBlocks
        val numShortBlocks = numBlocks - numLongBlocks

        val genPoly = reedSolomonGenerator(ecLen)
        val dataBlocks = ArrayList<ByteArray>(numBlocks)
        val ecBlocks = ArrayList<ByteArray>(numBlocks)
        var offset = 0
        for (i in 0 until numBlocks) {
            val blockLen = shortBlockDataLen + if (i >= numShortBlocks) 1 else 0
            val block = rawData.copyOfRange(offset, offset + blockLen)
            offset += blockLen
            dataBlocks.add(block)
            ecBlocks.add(reedSolomonRemainder(block, genPoly))
        }

        val maxDataLen = shortBlockDataLen + if (numLongBlocks > 0) 1 else 0
        val out = ByteArray(dataCap + numBlocks * ecLen)
        var pos = 0
        for (i in 0 until maxDataLen) {
            for (b in dataBlocks) {
                if (i < b.size) out[pos++] = b[i]
            }
        }
        for (i in 0 until ecLen) {
            for (ec in ecBlocks) {
                out[pos++] = ec[i]
            }
        }
        return out
    }

    private fun gfMul(a: Int, b: Int): Int {
        if (a == 0 || b == 0) return 0
        return GF_EXP[GF_LOG[a] + GF_LOG[b]]
    }

    private fun reedSolomonGenerator(degree: Int): IntArray {
        var poly = intArrayOf(1)
        for (i in 0 until degree) {
            val next = IntArray(poly.size + 1)
            val factor = GF_EXP[i]
            for (j in poly.indices) {
                next[j] = next[j] xor poly[j]
                next[j + 1] = next[j + 1] xor gfMul(poly[j], factor)
            }
            poly = next
        }
        return poly
    }

    private fun reedSolomonRemainder(data: ByteArray, gen: IntArray): ByteArray {
        val ecLen = gen.size - 1
        val rem = IntArray(ecLen)
        for (b in data) {
            val factor = (b.toInt() and 0xFF) xor rem[0]
            System.arraycopy(rem, 1, rem, 0, ecLen - 1)
            rem[ecLen - 1] = 0
            for (j in 0 until ecLen) {
                rem[j] = rem[j] xor gfMul(gen[j + 1], factor)
            }
        }
        return ByteArray(ecLen) { rem[it].toByte() }
    }

    private fun drawFunctionPatterns(
        version: Int,
        size: Int,
        modules: Array<BooleanArray>,
        isFunction: Array<BooleanArray>,
    ) {
        fun setFunc(x: Int, y: Int, dark: Boolean) {
            if (x in 0 until size && y in 0 until size) {
                modules[y][x] = dark
                isFunction[y][x] = true
            }
        }

        // 定位符（左上、右上、左下）及 1 模块白色分隔带
        val finders = listOf(0 to 0, size - 7 to 0, 0 to size - 7)
        for ((fx, fy) in finders) {
            for (dy in -1..7) {
                for (dx in -1..7) {
                    val x = fx + dx
                    val y = fy + dy
                    if (x !in 0 until size || y !in 0 until size) continue
                    val dark = dx in 0..6 && dy in 0..6 &&
                        (dx == 0 || dx == 6 || dy == 0 || dy == 6 || (dx in 2..4 && dy in 2..4))
                    setFunc(x, y, dark)
                }
            }
        }

        // 时序线
        for (i in 8 until size - 8) {
            setFunc(i, 6, i % 2 == 0)
            setFunc(6, i, i % 2 == 0)
        }

        // 对齐图案（Version >= 2）
        val align = ALIGN_POSITIONS[version]
        for (ay in align) {
            for (ax in align) {
                if (isFunction[ay][ax]) continue
                for (dy in -2..2) {
                    for (dx in -2..2) {
                        val dark = maxOf(kotlin.math.abs(dx), kotlin.math.abs(dy)) != 1
                        setFunc(ax + dx, ay + dy, dark)
                    }
                }
            }
        }

        // 格式信息占位区 + 固定暗模块
        for (i in 0..8) {
            if (i != 6) {
                setFunc(8, i, false)
                setFunc(i, 8, false)
            }
        }
        for (i in size - 8 until size) {
            setFunc(8, i, false)
            setFunc(i, 8, false)
        }
        setFunc(8, size - 8, true)

        // Version >= 7 版本信息（18 位 BCH）
        if (version >= 7) {
            var rem = version
            for (i in 0 until 12) rem = (rem shl 1) xor ((rem ushr 11) * 0x1F25)
            val bits = (version shl 12) or rem
            for (i in 0 until 18) {
                val dark = ((bits ushr i) and 1) != 0
                val a = size - 11 + (i % 3)
                val b = i / 3
                setFunc(a, b, dark)
                setFunc(b, a, dark)
            }
        }
    }

    private fun drawCodewords(
        size: Int,
        modules: Array<BooleanArray>,
        isFunction: Array<BooleanArray>,
        codewords: ByteArray,
    ) {
        var bitIdx = 0
        val totalBits = codewords.size * 8
        var right = size - 1
        var upward = true
        while (right >= 1) {
            if (right == 6) right--
            for (step in 0 until size) {
                val y = if (upward) size - 1 - step else step
                for (dx in 0..1) {
                    val x = right - dx
                    if (!isFunction[y][x]) {
                        val dark = if (bitIdx < totalBits) {
                            ((codewords[bitIdx ushr 3].toInt() ushr (7 - (bitIdx and 7))) and 1) != 0
                        } else {
                            false
                        }
                        modules[y][x] = dark
                        bitIdx++
                    }
                }
            }
            upward = !upward
            right -= 2
        }
    }

    private fun applyMask(
        size: Int,
        modules: Array<BooleanArray>,
        isFunction: Array<BooleanArray>,
        mask: Int,
    ) {
        for (y in 0 until size) {
            for (x in 0 until size) {
                if (isFunction[y][x]) continue
                val invert = when (mask) {
                    0 -> (x + y) % 2 == 0
                    1 -> y % 2 == 0
                    2 -> x % 3 == 0
                    3 -> (x + y) % 3 == 0
                    4 -> ((y / 2) + (x / 3)) % 2 == 0
                    5 -> (x * y) % 2 + (x * y) % 3 == 0
                    6 -> ((x * y) % 2 + (x * y) % 3) % 2 == 0
                    else -> ((x + y) % 2 + (x * y) % 3) % 2 == 0
                }
                if (invert) modules[y][x] = !modules[y][x]
            }
        }
    }

    private fun drawFormatBits(
        size: Int,
        modules: Array<BooleanArray>,
        isFunction: Array<BooleanArray>,
        mask: Int,
    ) {
        // ECC Level L = 0b01
        val data = (0b01 shl 3) or mask
        var rem = data
        for (i in 0 until 10) rem = (rem shl 1) xor ((rem ushr 9) * 0x537)
        val bits = ((data shl 10) or rem) xor 0x5412

        fun putBit(x: Int, y: Int, idx: Int) {
            modules[y][x] = ((bits ushr idx) and 1) != 0
            isFunction[y][x] = true
        }
        for (i in 0..5) putBit(8, i, i)
        putBit(8, 7, 6)
        putBit(8, 8, 7)
        putBit(7, 8, 8)
        for (i in 9..14) putBit(14 - i, 8, i)

        for (i in 0..7) putBit(size - 1 - i, 8, i)
        for (i in 8..14) putBit(8, size - 15 + i, i)
        modules[size - 8][8] = true
    }

    private fun computePenalty(size: Int, m: Array<BooleanArray>): Int {
        var penalty = 0
        for (y in 0 until size) {
            var runColor = m[y][0]
            var runLen = 1
            for (x in 1 until size) {
                if (m[y][x] == runColor) {
                    runLen++
                } else {
                    if (runLen >= 5) penalty += 3 + (runLen - 5)
                    runColor = m[y][x]
                    runLen = 1
                }
            }
            if (runLen >= 5) penalty += 3 + (runLen - 5)
        }
        for (x in 0 until size) {
            var runColor = m[0][x]
            var runLen = 1
            for (y in 1 until size) {
                if (m[y][x] == runColor) {
                    runLen++
                } else {
                    if (runLen >= 5) penalty += 3 + (runLen - 5)
                    runColor = m[y][x]
                    runLen = 1
                }
            }
            if (runLen >= 5) penalty += 3 + (runLen - 5)
        }
        for (y in 0 until size - 1) {
            for (x in 0 until size - 1) {
                val c = m[y][x]
                if (c == m[y][x + 1] && c == m[y + 1][x] && c == m[y + 1][x + 1]) penalty += 3
            }
        }
        var darkCount = 0
        for (row in m) for (cell in row) if (cell) darkCount++
        val total = size * size
        val k = kotlin.math.abs(darkCount * 20 - total * 10) / total
        penalty += k * 10
        return penalty
    }

    private class BitBuffer {
        private val bytes = ArrayList<Byte>()
        var bitLength: Int = 0
            private set

        fun append(value: Int, count: Int) {
            for (i in count - 1 downTo 0) {
                val bit = (value ushr i) and 1
                val byteIdx = bitLength ushr 3
                if (byteIdx >= bytes.size) bytes.add(0)
                if (bit != 0) {
                    bytes[byteIdx] = (bytes[byteIdx].toInt() or (1 shl (7 - (bitLength and 7)))).toByte()
                }
                bitLength++
            }
        }

        fun toByteArray(): ByteArray = ByteArray(bytes.size) { bytes[it] }
    }
}
