// 歌手、专辑和歌单详情页共用的封面色板、主题决策与艺术字渲染入口。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.*
import kotlinx.coroutines.delay
import androidx.compose.foundation.layout.Column
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AdaptiveContrast
import dev.codaomni.android.ui.components.AdaptiveContrastPalette
import kotlin.math.abs

/** 兼容既有测试与逻辑的粗粒度艺术字风格类别。 */
internal enum class ArtisticTitleStyle {
    EDITORIAL_CONDENSED,
    KINETIC_ITALIC,
    REGAL_WIDE_SERIF,
    CJK_EDITORIAL,
}

@Immutable
internal data class ArtistTonePalette(
    val canvasTop: Color,
    val canvasBottom: Color,
    val cardFill: Color,
    val cardBorder: Color,
    val primaryButtonBg: Color,
    val primaryButtonFg: Color,
    val sideOrbIconTint: Color,
    val artisticColor: Color,
    val artisticSecondaryColor: Color,
    val accentColor: Color,
    val accentLinked: Boolean,
    val mood: CoverVisualMood,
    val wordmarkPlan: ResolvedWordmarkPlan?,
    val fadeIn: Boolean = false,
    val portraitTopLuminance: Float,
    val canvasLuminance: Float,
    val contrast: AdaptiveContrastPalette,
)

// 外层以详情栈条目为键。内存命中直接提交，否则只等待首张图，超时后固定素排，高清替换与分页不能重选。
@Composable
internal fun rememberDetailTonePalette(
    coverBmp: ImageBitmap?,
    entityKey: String,
    title: String,
    kind: DetailEntityKind,
    isLight: Boolean,
    coverUrl: String?,
    loading: Boolean,
    metadata: ArtisticPageMetadata = ArtisticPageMetadata(),
): ArtistTonePalette? {
    val awaitingUrl = coverUrl.isNullOrBlank() && loading
    val waiting = coverBmp == null && (awaitingUrl || !coverUrl.isNullOrBlank())
    val initialWait = remember(kind, isLight) { waiting }
    var expired by remember(kind, isLight) { mutableStateOf(false) }
    var committed by remember(kind, isLight) { mutableStateOf<ArtistTonePalette?>(null) }
    committed?.let { return it }
    if (waiting && !expired) {
        LaunchedEffect(kind, isLight, awaitingUrl) {
            // 首次取元数据期间可能尚无图片地址。地址返回后再独立计算解码等待时间。
            delay(if (awaitingUrl) 1800L else 420L)
            expired = true
        }
        return null
    }
    val tone = remember(kind, isLight) {
        extractDetailTonePalette(coverBmp, entityKey, title, kind, isLight, metadata).copy(fadeIn = initialWait)
    }
    SideEffect { committed = tone }
    return tone
}

internal fun extractArtistTonePalette(
    avatarBmp: ImageBitmap?,
    artistKey: String,
    isLight: Boolean,
    artistName: String = artistKey,
): ArtistTonePalette = extractDetailTonePalette(
    coverBmp = avatarBmp,
    entityKey = artistKey,
    title = artistName,
    kind = DetailEntityKind.ARTIST,
    isLight = isLight,
)

/** 基于封面像素情绪分析与名称特征，构建主色融底画布、反色对比度与克制点缀联动色板。 */
internal fun extractDetailTonePalette(
    coverBmp: ImageBitmap?,
    entityKey: String,
    title: String,
    kind: DetailEntityKind,
    isLight: Boolean,
    metadata: ArtisticPageMetadata = ArtisticPageMetadata(),
): ArtistTonePalette {
    val analysis = analyzeCoverMood(coverBmp, "$kind:$entityKey", isLight)
    return buildTonePaletteFromAnalysis(analysis, entityKey, title, kind, isLight, metadata)
}

internal fun buildTonePaletteFromAnalysis(
    analysis: CoverMoodAnalysis,
    entityKey: String,
    title: String,
    kind: DetailEntityKind,
    isLight: Boolean,
    metadata: ArtisticPageMetadata = ArtisticPageMetadata(),
): ArtistTonePalette {
    val baseH = analysis.dominantHue
    val baseS = if (analysis.fromArtwork) analysis.dominantSat else 0f
    val baseL = if (analysis.fromArtwork) analysis.dominantLight else if (isLight) .74f else .15f

    // 黑白低饱和封面呈现电影级石墨灰/黑曜石底色（对齐 Korn / Nirvana / RHCP）；彩色封面呈现饱满通透主色铺底（对齐 Bowie / Green Day）。
    val canvasTop = when {
        baseS < 0.11f -> {
            val tunedL = when {
                analysis.overallLuminance <= 0.16f -> 0.06f
                analysis.mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST -> baseL.coerceIn(0.18f, 0.42f)
                else -> baseL.coerceIn(0.12f, if (isLight) 0.74f else 0.30f)
            }
            Color.hsl(baseH, baseS * 0.42f, tunedL)
        }
        analysis.mood == CoverVisualMood.NEON_CYBER || analysis.mood == CoverVisualMood.DARK_DRAMATIC -> {
            Color.hsl(baseH, (baseS * 0.78f).coerceIn(0.18f, 0.54f), baseL.coerceIn(0.10f, 0.28f))
        }
        else -> {
            val tunedS = (baseS * 0.88f).coerceIn(0.22f, 0.62f)
            val tunedL = baseL.coerceIn(0.22f, 0.68f)
            Color.hsl(baseH, tunedS, tunedL)
        }
    }

    val canvasLum = AdaptiveContrast.computeRelativeLuminance(canvasTop)
    val canvasBottom = lerp(
        canvasTop,
        Color(0xFF090B10),
        if (canvasLum > 0.52f) 0.18f else 0.36f,
    )
    val contrast = AdaptiveContrast.resolve(canvasLum)

    val wordmarkPlan = if (kind == DetailEntityKind.ARTIST) {
        eligibleArtistPlan(ArtisticThemeContext(title, entityKey, kind, analysis, metadata))
    } else null
    val signature = wordmarkPlan?.template?.id?.signatureColor()
    val tunedAccent = tuneAccentForBackdrop(signature ?: analysis.accentColor, canvasTop, minContrast = 3.6f)
    val accentLinked = wordmarkPlan?.accentLinked == true

    val neutralPlayBg = if (contrast.isBrightBackdrop) Color(0xF5141620) else Color(0xFAFFFFFF)
    val neutralPlayFg = if (contrast.isBrightBackdrop) {
        Color.White
    } else {
        lerp(Color(0xFF101218), canvasTop, 0.45f)
    }

    val primaryButtonBg: Color
    val primaryButtonFg: Color
    val sideOrbIconTint: Color
    val artisticPrimary: Color

    if (accentLinked) {
        primaryButtonBg = tunedAccent
        val accentLum = AdaptiveContrast.computeRelativeLuminance(tunedAccent)
        primaryButtonFg = if (accentLum >= 0.42f) Color(0xFF14161D) else Color(0xFAFFFFFF)
        sideOrbIconTint = tunedAccent
        artisticPrimary = tunedAccent
    } else {
        primaryButtonBg = neutralPlayBg
        primaryButtonFg = neutralPlayFg
        sideOrbIconTint = contrast.inkPrimary
        artisticPrimary = contrast.inkPrimary
    }

    val artisticSecondary = lerp(artisticPrimary, canvasTop, 0.18f)
    val cardFill = if (contrast.isBrightBackdrop) Color.White.copy(alpha = 0.40f) else Color.White.copy(alpha = 0.14f)
    val cardBorder = if (contrast.isBrightBackdrop) Color.Black.copy(alpha = 0.08f) else Color.White.copy(alpha = 0.16f)

    return ArtistTonePalette(
        canvasTop = canvasTop,
        canvasBottom = canvasBottom,
        cardFill = cardFill,
        cardBorder = cardBorder,
        primaryButtonBg = primaryButtonBg,
        primaryButtonFg = primaryButtonFg,
        sideOrbIconTint = sideOrbIconTint,
        artisticColor = artisticPrimary,
        artisticSecondaryColor = artisticSecondary,
        accentColor = tunedAccent,
        accentLinked = accentLinked,
        mood = analysis.mood,
        wordmarkPlan = wordmarkPlan,
        portraitTopLuminance = analysis.portraitTopLuminance,
        canvasLuminance = canvasLum,
        contrast = contrast,
    )
}

/** 判定当前标题是否默认启用海报级艺术字（支持英文、中文及混合名称，过长标题自动切换清晰正文体）。 */
internal fun shouldEnableArtisticTitle(title: String): Boolean {
    val trimmed = title.trim()
    if (trimmed.length !in 2..22 || trimmed.count { !it.isLetterOrDigit() && !it.isWhitespace() } > 2) return false
    if (trimmed.any { it in "()（）[]【】{}《》" || it.isSurrogate() }) return false
    val profile = analyzeTitleText(trimmed)
    return profile.visualLength in 2f..21f && profile.wordCount <= 4
}

/** 兼容既有单测的粗粒度风格归类函数。 */
internal fun resolveArtisticStyle(artistName: String): ArtisticTitleStyle {
    val trimmed = artistName.trim()
    val hasCjk = trimmed.any { it.isCjkGlyph() }
    if (hasCjk) return ArtisticTitleStyle.CJK_EDITORIAL
    val words = trimmed.split(' ').filter { it.isNotBlank() }
    val hash = abs(trimmed.lowercase().hashCode())
    return when {
        words.size == 1 && trimmed.length <= 9 -> ArtisticTitleStyle.REGAL_WIDE_SERIF
        words.size == 2 && hash % 2 == 0 -> ArtisticTitleStyle.EDITORIAL_CONDENSED
        else -> ArtisticTitleStyle.KINETIC_ITALIC
    }
}

/** 原生画布渲染整页选定的艺术字，关闭时使用常规排版。 */
@Composable
internal fun ArtistHeroTitleText(
    artistName: String,
    tone: ArtistTonePalette,
    artisticEnabled: Boolean,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val shadowColor = if (tone.contrast.isBrightBackdrop) {
        Color.White.copy(alpha = 0.42f)
    } else {
        Color.Black.copy(alpha = 0.46f)
    }

    val activePlan = tone.wordmarkPlan
    if (!artisticEnabled || activePlan == null || activePlan.textProfile.normalized != artistName.trim()) {
        val (name, edition) = remember(artistName) { splitDetailTitle(artistName) }
        Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            val size = when {
                compact -> 21
                analyzeTitleText(name).visualLength > 18 -> 24
                else -> 29
            }
            Text(
                text = name,
                style = TextStyle(
                    color = tone.contrast.inkPrimary,
                    fontSize = size.sp,
                    lineHeight = (size + 5).sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = TextAlign.Center,
                    shadow = Shadow(color = shadowColor, offset = Offset(0f, 2.5f), blurRadius = 14f),
                ),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (edition.isNotBlank()) {
                Text(
                    edition, color = tone.contrast.inkSecondary, fontSize = if (compact) 13.sp else 15.sp,
                    fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        return
    }
    val renderPalette = remember(tone, activePlan) {
        WordmarkRenderPalette(
            primaryInk = tone.contrast.inkPrimary,
            secondaryInk = tone.artisticSecondaryColor,
            accentColor = tone.accentColor,
            canvasBackdrop = tone.canvasTop,
            isBrightBackdrop = tone.contrast.isBrightBackdrop,
            accentLinked = activePlan.accentLinked,
        )
    }
    ArtisticWordmarkCanvas(
        title = artistName,
        plan = activePlan,
        palette = renderPalette,
        modifier = modifier,
    )
}

private val editionSuffix = Regex("""^(.+?)\s*[（(【\[]([^()（）【】\[\]]+)[)）】\]]$""")

internal fun splitDetailTitle(title: String): Pair<String, String> {
    val match = editionSuffix.matchEntire(title.trim()) ?: return title.trim() to ""
    return match.groupValues[1].trim() to match.groupValues[2].trim()
}
