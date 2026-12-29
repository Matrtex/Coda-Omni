// 校验私有字体的 Unicode 映射并装载同一字体，缺字或装载异常时拒绝海报。
package dev.codaomni.android.ui.screens

import android.content.res.AssetManager
import android.graphics.Typeface
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentHashMap

internal class DisplayFont(val typeface: Typeface, private val cmap: ByteBuffer) {
    private fun u16(offset: Int) = cmap.getShort(offset).toInt() and 65535

    // 当前目录仅认证基本多文种平面的单码点拉丁字素，读取 Unicode 格式 4 分段表。
    fun covers(code: Int): Boolean {
        val count = u16(6) / 2
        for (i in 0 until count) {
            if (code > u16(14 + 2 * i)) continue
            val start = u16(16 + 2 * count + 2 * i)
            if (code < start) return false
            val delta = u16(16 + 4 * count + 2 * i)
            val address = 16 + 6 * count + 2 * i
            val offset = u16(address)
            val index = if (offset == 0) code else u16(address + offset + 2 * (code - start))
            return index != 0 && ((index + delta) and 65535) != 0
        }
        return false
    }
}

internal class ArtisticWordmarkFonts(private val assets: AssetManager) {
    private val cache = ConcurrentHashMap<WordmarkGlyphStyle, DisplayFont>()

    fun load(style: WordmarkGlyphStyle): DisplayFont? {
        cache[style]?.let { return it }
        val path = "fonts/" + style.file
        val font = runCatching {
            val buf = ByteBuffer.wrap(assets.open(path).use { it.readBytes() })
            val table = (0 until buf.getShort(4).toInt()).map { 12 + 16 * it }
                .first { buf.getInt(it) == 0x636d6170 }
            val base = buf.getInt(table + 8)
            val offset = (0 until buf.getShort(base + 2).toInt()).map { base + 4 + it * 8 }
                .filter {
                    buf.getShort(it).toInt() == 0 ||
                        (buf.getShort(it).toInt() == 3 && buf.getShort(it + 2).toInt() == 1)
                }
                .map { base + buf.getInt(it + 4) }.first { buf.getShort(it).toInt() == 4 }
            buf.position(offset)
            DisplayFont(Typeface.Builder(assets, path).build() ?: return null, buf.slice())
        }.getOrNull() ?: return null
        cache[style] = font
        return font
    }
}
