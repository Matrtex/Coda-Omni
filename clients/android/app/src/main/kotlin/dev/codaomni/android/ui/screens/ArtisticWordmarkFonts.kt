// 详情页海报级艺术字开源展示字体加载器（SIL OFL 1.1 / Apache-2.0）：支持 Android Assets 与离线单测加载并自动按中英文语种路由。

package dev.codaomni.android.ui.screens

import android.content.res.AssetManager
import android.graphics.Typeface
import android.os.Build
import java.io.File
import java.util.concurrent.ConcurrentHashMap

internal object ArtisticWordmarkFonts {
    private val cache = ConcurrentHashMap<String, Typeface>()
    @Volatile
    private var assetManager: AssetManager? = null
    @Volatile
    private var localFontDir: File? = null

    fun initialize(assets: AssetManager) {
        if (assetManager == null) {
            assetManager = assets
        }
    }

    /** 供离线单测/渲染验证直接指向 assets/fonts 目录。 */
    internal fun overrideFontDirectory(dir: File?) {
        localFontDir = dir
        cache.clear()
    }

    fun resolve(style: WordmarkGlyphStyle, text: String = ""): Typeface {
        val hasCjk = text.any { it.isCjkGlyph() }
        val fileName = if (hasCjk) {
            cjkFontFileFor(style)
        } else {
            latinFontFileFor(style)
        }
        loadBundled(fileName)?.let { return it }
        return fallbackSystemTypeface(style)
    }

    private fun cjkFontFileFor(style: WordmarkGlyphStyle): String = when (style) {
        WordmarkGlyphStyle.CALLIGRAPHY_SERIF,
        WordmarkGlyphStyle.SCRATCH_HAND,
        WordmarkGlyphStyle.GRUNGE_MARKER -> "coda_cjk_brush.ttf"
        else -> "coda_cjk_sculpt.ttf"
    }

    private fun latinFontFileFor(style: WordmarkGlyphStyle): String = when (style) {
        WordmarkGlyphStyle.TALL_SERIF -> "abril_fatface.ttf"
        WordmarkGlyphStyle.HAIRLINE_SERIF,
        WordmarkGlyphStyle.WIDE_SCULPTED_SERIF,
        WordmarkGlyphStyle.CALLIGRAPHY_SERIF -> "coda_cinzel_bold.ttf"
        WordmarkGlyphStyle.METAL_GOTHIC -> "metal_mania.ttf"
        WordmarkGlyphStyle.GEOMETRIC_SANS -> "coda_syne_extrabold.ttf"
        WordmarkGlyphStyle.ULTRA_THIN_SANS -> "major_mono.ttf"
        WordmarkGlyphStyle.HEAVY_POSTER -> "bungee.ttf"
        WordmarkGlyphStyle.GRUNGE_MARKER -> "permanent_marker.ttf"
        WordmarkGlyphStyle.SCRATCH_HAND -> "sedgwick_brush.ttf"
        WordmarkGlyphStyle.CYBER_MECH -> "coda_orbitron_extrabold.ttf"
        WordmarkGlyphStyle.NEON_INLINE -> "monoton.ttf"
        WordmarkGlyphStyle.MONO_TECH -> "major_mono.ttf"
        WordmarkGlyphStyle.BOLD_ITALIC -> "audiowide.ttf"
        WordmarkGlyphStyle.SCULPTED_CJK -> "coda_cinzel_bold.ttf"
    }

    private fun loadBundled(fileName: String): Typeface? {
        cache[fileName]?.let { return it }
        val loaded = localFontDir?.let { dir ->
            val f = File(dir, fileName)
            if (f.isFile) runCatching { Typeface.createFromFile(f) }.getOrNull() else null
        } ?: assetManager?.let { am ->
            runCatching { Typeface.createFromAsset(am, "fonts/$fileName") }.getOrNull()
        }
        if (loaded != null) {
            cache[fileName] = loaded
        }
        return loaded
    }

    private fun fallbackSystemTypeface(style: WordmarkGlyphStyle): Typeface {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            return when (style) {
                WordmarkGlyphStyle.TALL_SERIF,
                WordmarkGlyphStyle.METAL_GOTHIC -> Typeface.create(Typeface.SERIF, 800, false)
                WordmarkGlyphStyle.HAIRLINE_SERIF -> Typeface.create(Typeface.SERIF, 300, false)
                WordmarkGlyphStyle.GEOMETRIC_SANS,
                WordmarkGlyphStyle.CYBER_MECH -> Typeface.create(Typeface.SANS_SERIF, 800, false)
                WordmarkGlyphStyle.ULTRA_THIN_SANS -> Typeface.create(Typeface.SANS_SERIF, 200, false)
                WordmarkGlyphStyle.HEAVY_POSTER,
                WordmarkGlyphStyle.GRUNGE_MARKER,
                WordmarkGlyphStyle.NEON_INLINE -> Typeface.create(Typeface.SANS_SERIF, 900, false)
                WordmarkGlyphStyle.SCRATCH_HAND -> Typeface.create(Typeface.SERIF, 600, true)
                WordmarkGlyphStyle.MONO_TECH -> Typeface.create(Typeface.MONOSPACE, 700, false)
                WordmarkGlyphStyle.CALLIGRAPHY_SERIF,
                WordmarkGlyphStyle.SCULPTED_CJK,
                WordmarkGlyphStyle.WIDE_SCULPTED_SERIF -> Typeface.create(Typeface.SERIF, 700, false)
                WordmarkGlyphStyle.BOLD_ITALIC -> Typeface.create(Typeface.SANS_SERIF, 900, true)
            }
        }
        return when (style) {
            WordmarkGlyphStyle.TALL_SERIF,
            WordmarkGlyphStyle.METAL_GOTHIC,
            WordmarkGlyphStyle.WIDE_SCULPTED_SERIF,
            WordmarkGlyphStyle.SCULPTED_CJK,
            WordmarkGlyphStyle.CALLIGRAPHY_SERIF -> Typeface.create(Typeface.SERIF, Typeface.BOLD)
            WordmarkGlyphStyle.HAIRLINE_SERIF -> Typeface.create(Typeface.SERIF, Typeface.NORMAL)
            WordmarkGlyphStyle.ULTRA_THIN_SANS -> Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
            WordmarkGlyphStyle.SCRATCH_HAND -> Typeface.create(Typeface.SERIF, Typeface.BOLD_ITALIC)
            WordmarkGlyphStyle.MONO_TECH -> Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            WordmarkGlyphStyle.BOLD_ITALIC -> Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD_ITALIC)
            else -> Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
    }
}
