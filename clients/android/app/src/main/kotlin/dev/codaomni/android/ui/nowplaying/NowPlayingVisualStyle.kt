// 音乐大屏 iOS 26/27 视觉体系：封面主色柔和点缀调色板与全局统一液态玻璃图标钮（与播放胶囊共用同一套光学参数，零死黑圆、零孤立白边）。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.screens.neutralOn
import dev.codaomni.android.ui.components.compactGlass
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams

@Immutable
internal data class NowPlayingAccentPalette(
    val textAccent: Color,
    val subtitleAccent: Color,
    val iconTint: Color,
    val iconActiveTint: Color,
    val deckInk: Color,
    val dissolveMid: Color,
    val dissolveBottom: Color,
)

/** 按当前歌曲封面主色生成柔和文字点缀色与进度条微染（仅作用于文字/图标点缀，玻璃材质严格由全局统一光学引擎负责）。 */
internal fun deriveNowPlayingPalette(fluidColors: FluidColors): NowPlayingAccentPalette {
    // 控件落在下方光团与护字幕之上，用合成后的近似底色选取黑白前景。
    val level = fluidColors.luminance.coerceIn(0f, 1f)
    val (_, mid, bottom) = computeBackdropScrimStops(level >= 0.62f)
    val shade = lerp(mid, bottom, .42f)
    val base = lerp(Color(level, level, level), fluidColors.quaternary, .28f)
    val deckInk = neutralOn(lerp(base, shade.copy(alpha = 1f), shade.alpha))
    val brightAccent = lerp(fluidColors.accent, Color.White, 0.46f)
    val subtitleTint = lerp(fluidColors.accent, Color.White, 0.64f).copy(alpha = 0.86f)
    val dissolveMid = lerp(fluidColors.primary, Color(0xFF0E1017), 0.36f)
    val dissolveBottom = lerp(fluidColors.quaternary, Color(0xFF0B0C12), 0.48f)
    val iconTint = lerp(Color.White, fluidColors.accent, 0.14f).copy(alpha = 0.92f)
    return NowPlayingAccentPalette(
        textAccent = brightAccent,
        subtitleAccent = subtitleTint,
        iconTint = iconTint,
        iconActiveTint = brightAccent,
        deckInk = deckInk,
        dissolveMid = dissolveMid,
        dissolveBottom = dissolveBottom,
    )
}

/** 播放大屏圆形液态玻璃图标钮：严格复用播放胶囊同一套 LiquidGlassOpticalParams 实时折射着色器，零死黑圆、零孤立白边。 */
@Composable
internal fun NowPlayingGlassIconOrb(
    glyph: CodaSfGlyph,
    contentDescription: String,
    palette: NowPlayingAccentPalette,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 40.dp,
    iconSize: Dp = 18.dp,
    active: Boolean = false,
    tintOverride: Color? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scaleState = animateFloatAsState(
        targetValue = if (pressed) 0.95f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        visibilityThreshold = 0.001f,
        label = "npGlassOrbScale",
    )
    val pressGlowState = animateFloatAsState(
        targetValue = if (pressed) 1f else 0f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 420f),
        visibilityThreshold = 0.001f,
        label = "npGlassOrbGlow",
    )
    val iconColor = tintOverride ?: if (active) palette.iconActiveTint else palette.iconTint

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer {
                val s = scaleState.value
                scaleX = s
                scaleY = s
            }
            .compactGlass(false) { pressGlowState.value }
            .drawWithContent {
                if (active) {
                    val glowTint = tintOverride ?: palette.textAccent
                    drawCircle(
                        brush = Brush.radialGradient(
                            colors = listOf(glowTint.copy(alpha = 0.22f), Color.Transparent),
                        ),
                        radius = this.size.minDimension * 0.46f,
                    )
                }
                drawContent()
            }
            .semantics { this.contentDescription = contentDescription }
            .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        CodaSfIcon(
            glyph = glyph,
            tint = iconColor,
            size = iconSize,
        )
    }
}
