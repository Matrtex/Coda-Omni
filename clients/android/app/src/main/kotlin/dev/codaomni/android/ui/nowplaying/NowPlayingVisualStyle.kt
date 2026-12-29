// 音乐大屏 iOS 27 视觉体系：封面主色文字点缀调色板、全出血融底封面舞台（保留银盐颗粒）与液态玻璃模糊变色图标钮。

package dev.codaomni.android.ui.nowplaying

import android.graphics.Matrix
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageShader
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.iosLiquidGlass

@Immutable
internal data class NowPlayingAccentPalette(
    val textAccent: Color,
    val subtitleAccent: Color,
    val iconTint: Color,
    val iconActiveTint: Color,
    val scrubberFill: Color,
    val dissolveMid: Color,
    val dissolveBottom: Color,
    val orbFill: Color,
    val orbBorder: Color,
)

/** 按当前歌曲封面主色生成柔和文字点缀色、液态玻璃图标微染与融底氛围色（对齐图 1）。 */
internal fun deriveNowPlayingPalette(fluidColors: FluidColors): NowPlayingAccentPalette {
    val brightAccent = lerp(fluidColors.accent, Color.White, 0.42f)
    val subtitleTint = lerp(fluidColors.accent, Color.White, 0.58f).copy(alpha = 0.88f)
    val dissolveMid = lerp(fluidColors.primary, Color(0xFF0E1017), 0.36f)
    val dissolveBottom = lerp(fluidColors.quaternary, Color(0xFF0B0C12), 0.48f)
    val iconTint = lerp(Color.White, fluidColors.accent, 0.18f).copy(alpha = 0.92f)
    return NowPlayingAccentPalette(
        textAccent = brightAccent,
        subtitleAccent = subtitleTint,
        iconTint = iconTint,
        iconActiveTint = brightAccent,
        scrubberFill = lerp(Color.White, fluidColors.accent, 0.28f).copy(alpha = 0.94f),
        dissolveMid = dissolveMid,
        dissolveBottom = dissolveBottom,
        orbFill = lerp(fluidColors.primary, Color(0xFF1A1C24), 0.55f).copy(alpha = 0.56f),
        orbBorder = lerp(Color.White, fluidColors.accent, 0.35f).copy(alpha = 0.24f),
    )
}

/** 图 1 同款全出血音乐封面舞台：顶部通边呈现高清封面，中下段丝滑溶入封面主色调并叠加银盐胶片颗粒。 */
@Composable
internal fun FullBleedCoverBackdrop(
    songKey: String,
    artwork: ImageBitmap?,
    palette: NowPlayingAccentPalette,
    coverVisibility: Float,
    modifier: Modifier = Modifier,
) {
    if (coverVisibility <= 0.01f) return
    val grainScale = (LocalDensity.current.density * 0.52f).coerceIn(1.1f, 1.85f)
    val grainBrush = remember(grainScale) {
        val shader = ImageShader(AndroidFilmGrainTile, TileMode.Repeated, TileMode.Repeated)
        shader.setLocalMatrix(Matrix().apply { setScale(grainScale, grainScale) })
        ShaderBrush(shader)
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .graphicsLayer { alpha = coverVisibility.coerceIn(0f, 1f) },
    ) {
        if (artwork != null) {
            androidx.compose.runtime.key(songKey) {
                Crossfade(artwork, label = "fullBleedCover") { frame ->
                    Image(
                        bitmap = frame,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        alignment = Alignment.TopCenter,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        } else {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            0.0f to palette.dissolveMid,
                            1.0f to palette.dissolveBottom,
                        ),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = palette.textAccent.copy(alpha = 0.32f),
                    size = 96.dp,
                )
            }
        }

        // 顶部极轻状态栏护字暗角 + 中下段平滑融色遮罩（让封面无缝过渡到播控区，彻底无硬切边）
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.00f to Color.Black.copy(alpha = 0.24f),
                        0.12f to Color.Transparent,
                        0.44f to Color.Transparent,
                        0.58f to palette.dissolveMid.copy(alpha = 0.72f),
                        0.72f to palette.dissolveMid.copy(alpha = 0.94f),
                        1.00f to palette.dissolveBottom.copy(alpha = 0.98f),
                    ),
                ),
        )

        // 保留银盐胶片微颗粒纹理，覆于全出血封面与融色区之上
        Canvas(modifier = Modifier.fillMaxSize()) {
            drawRect(brush = grainBrush, alpha = 0.048f)
        }
    }
}

/** iOS 27 液态玻璃模糊变色圆形微图标钮：背景实时折射磨砂 + 封面主色微染光泽，按压时弹性膨大。 */
@Composable
internal fun NowPlayingGlassIconOrb(
    glyph: CodaSfGlyph,
    contentDescription: String,
    palette: NowPlayingAccentPalette,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 36.dp,
    iconSize: Dp = 16.dp,
    active: Boolean = false,
    tintOverride: Color? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 1.09f else 1f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
        label = "npGlassOrbScale",
    )
    val iconColor = tintOverride ?: if (active) palette.iconActiveTint else palette.iconTint

    Box(
        modifier = modifier
            .size(size)
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .iosLiquidGlass(
                cornerRadius = 99.dp,
                tintAlpha = if (active) 0.54f else 0.44f,
                elevation = 8.dp,
                isLight = false,
                pressGlow = if (pressed) 0.85f else 0f,
            )
            .clip(CircleShape)
            .background(if (active) palette.textAccent.copy(alpha = 0.22f) else palette.orbFill)
            .border(0.75.dp, if (active) palette.textAccent.copy(alpha = 0.45f) else palette.orbBorder, CircleShape)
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
