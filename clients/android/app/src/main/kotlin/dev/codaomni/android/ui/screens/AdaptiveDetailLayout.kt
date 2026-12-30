// 详情页的全幅底色独立于安全区，横屏固定左侧封面与播放区，右侧独立滚动。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.LocalPane
import dev.codaomni.android.ui.components.*

internal val LocalSplitHero = compositionLocalOf { false }
internal val LocalDetailFrame = compositionLocalOf<Modifier> { Modifier.fillMaxSize() }

@Composable
internal fun AdaptiveDetailLayout(
    state: LazyListState,
    tone: ArtistTonePalette,
    summary: String,
    expanded: Boolean,
    onExpand: () -> Unit,
    fullBleedCover: Boolean = true,
    hero: @Composable () -> Unit,
    info: @Composable () -> Unit,
    tracks: LazyListScope.() -> Unit,
) {
    val pane = LocalPane.current
    val frame = LocalDetailFrame.current
    val (portrait, light) = rememberImmersivePortraitState(state, tone, fullBleedCover)
    LaunchedEffect(expanded) { if (expanded) state.animateScrollToItem(0) }
    val bottom = rememberPageBottomInset()
    Box(
        Modifier.fillMaxSize()
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
            .background(Brush.verticalGradient(0f to tone.canvasTop, .56f to tone.canvasTop, 1f to tone.canvasBottom)),
    ) {
        if (!pane.splitDetail) {
            LazyColumn(
                state = state,
                modifier = if (fullBleedCover) frame.immersiveDetailBackdrop(tone, portrait, light) else frame,
                contentPadding = PaddingValues(bottom = bottom),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                item(key = "intro") {
                    Column {
                        hero()
                        info()
                    }
                }
                tracks()
            }
        } else {
            Row(frame.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top)).padding(bottom = bottom)) {
                Box(Modifier.weight(.44f)) {
                    CompositionLocalProvider(LocalSplitHero provides true) { hero() }
                }
                LazyColumn(
                    state = state,
                    modifier = Modifier.weight(.56f).fillMaxHeight(),
                    contentPadding = PaddingValues(top = 8.dp, bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    item(key = "intro") {
                        if (!expanded && summary.isNotBlank()) {
                            Text(
                                remember(summary) { detailDescription(summary).trim().replace(Regex("\\s+"), " ") },
                                color = tone.contrast.inkSecondary,
                                fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(horizontal = 18.dp).clickable(onClick = onExpand),
                            )
                        }
                        info()
                    }
                    tracks()
                }
            }
        }
    }
}

@Composable
internal fun LandscapeDetailHero(
    title: String,
    image: ImageBitmap?,
    placeholder: CodaSfGlyph,
    tone: ArtistTonePalette,
    artist: ArtistHero?,
    subtitle: String?,
    onSubtitle: (() -> Unit)?,
    onBack: () -> Unit,
    controls: @Composable () -> Unit,
) {
    val light = tone.contrast.isBrightBackdrop
    val ink = tone.contrast.inkPrimary
    BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = 6.dp, vertical = 4.dp)) {
        val available = maxHeight
        val coverSize = minOf(maxWidth - 92.dp, maxHeight - 136.dp, 288.dp).coerceAtLeast(64.dp)
        Column(
            modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = available),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        ) {
            Box(
                Modifier.size(coverSize).clip(IosSquircleShape(coverSize * .115f)).background(tone.contrast.surface),
                contentAlignment = Alignment.Center,
            ) {
                if (image != null) Image(image, title, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else CodaSfIcon(placeholder, tint = ink.copy(alpha = .45f), size = 40.dp)
            }
            ArtistHeroTitleText(title, tone, artist != null, true, artist?.waiting == true, artist?.plan)
            if (!subtitle.isNullOrBlank()) {
                Text(
                    subtitle + if (onSubtitle == null) "" else "  ›", color = ink,
                    fontWeight = FontWeight.Medium, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = if (onSubtitle == null) Modifier else Modifier.clickable(onClick = onSubtitle),
                )
            }
            controls()
        }
        LiquidGlassOrbButton(38.dp, onBack, isLight = light) {
            CodaSfIcon(CodaSfGlyph.ChevronLeft, tint = ink, size = 15.dp, contentDescription = "返回")
        }
        if (artist?.toggle != null) {
            LiquidGlassOrbButton(38.dp, artist.toggle, Modifier.align(Alignment.TopEnd), light) {
                CodaSfIcon(
                    CodaSfGlyph.Sparkles, tint = if (artist.plan != null) ink else ink.copy(alpha = .5f),
                    size = 16.dp, contentDescription = "切换艺术字体",
                )
            }
        }
    }
}
