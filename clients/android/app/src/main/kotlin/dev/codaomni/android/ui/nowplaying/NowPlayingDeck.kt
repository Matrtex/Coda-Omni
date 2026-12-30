// 全屏播放台的无底色控件、音质入口与更多菜单。


package dev.codaomni.android.ui.nowplaying

import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.layout.heightIn
import dev.codaomni.android.ui.components.iosTactileClickable
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.Canvas
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.layout.layout
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.drawSoftCapsuleAmbientShadow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.MusicFormatters

@Composable
internal fun NowPlayingDeck(
    fraction: Float,
    elapsed: Long,
    remaining: Long,
    quality: String,
    playing: Boolean,
    compact: Boolean,
    onQuality: (() -> Unit)?,
    onPreview: (Float) -> Unit,
    onCommit: (Float) -> Unit,
    onCancel: () -> Unit,
    onPrev: () -> Unit,
    onPlay: () -> Unit,
    onNext: () -> Unit,
    onMore: () -> Unit,
    accentPalette: NowPlayingAccentPalette = deriveNowPlayingPalette(FluidColors.seeded("default")),
    onOpenQuality: (() -> Unit)? = null,
    qualityMenuOpen: Boolean = false,
    onOpenQueue: (() -> Unit)? = null,
    onOpenComments: (() -> Unit)? = null,
    commentBadge: String = "",
) {
    val ink = accentPalette.deckInk
    Column(
        modifier = if (compact) {
            Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(horizontal = 4.dp, vertical = 2.dp)
        } else {
            Modifier.fillMaxWidth()
        },
    ) {
        // 保留滑动热区，时间和音质共用下方一行。
        FluidThinScrubber(
            fraction = fraction,
            trackBgColor = ink.copy(alpha = 0.23f),
            trackFillColor = ink.copy(alpha = 0.72f),
            onScrubStartOrMove = onPreview,
            onScrubEnd = onCommit,
            onCancel = onCancel,
        )

        // 2. 时间轴与居中封面点缀色音质标
        Row(
            modifier = Modifier.fillMaxWidth().layout { measurable, constraints ->
                val row = measurable.measure(constraints)
                val overlap = 10.dp.roundToPx()
                layout(row.width, row.height - overlap) { row.place(0, -overlap) }
            },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = MusicFormatters.formatDuration(elapsed),
                modifier = Modifier.weight(1f),
                color = ink.copy(alpha = 0.68f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
            Box(Modifier.weight(1.5f), contentAlignment = Alignment.Center) {
                Row(
                    modifier = Modifier
                        .heightIn(min = if (compact) 36.dp else 44.dp)
                        .semantics { selected = qualityMenuOpen }
                        .then(
                            if (onQuality == null) Modifier else Modifier.iosTactileClickable(role = Role.Button, onClickLabel = "切换播放音质", onClick = onQuality),
                        )
                        .padding(horizontal = 10.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.AudioQuality,
                        tint = ink,
                        size = 15.dp,
                    )
                    Text(
                        text = quality.ifBlank { "无损原声" },
                        color = if (ink == Color.Black) ink else accentPalette.textAccent,
                        fontSize = 12.sp,
                        fontWeight = if (qualityMenuOpen) FontWeight.ExtraBold else FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Text(
                text = "-${MusicFormatters.formatDuration(remaining)}",
                modifier = Modifier.weight(1f),
                textAlign = TextAlign.End,
                color = ink.copy(alpha = 0.68f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }

        Spacer(Modifier.height(if (compact) 2.dp else 7.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = if (compact) Arrangement.SpaceBetween else Arrangement.SpaceEvenly,
        ) {
            val pane = dev.codaomni.android.LocalPane.current
            if (compact && (!pane.landscapePlayer || pane.width >= 540.dp)) Spacer(Modifier.size(40.dp))
            val side = if (compact) 48.dp else 56.dp
            val symbol = if (compact) 35.dp else 47.dp
            DeckButton(CodaSfGlyph.Backward, "上一首", ink, onPrev, side, symbol)
            DeckButton(
                if (playing) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                if (playing) "暂停" else "播放", ink, onPlay,
                if (compact) 52.dp else 68.dp, if (compact) 43.dp else 56.dp,
            )
            DeckButton(CodaSfGlyph.Forward, "下一首", ink, onNext, side, symbol)
            if (compact) DeckButton(CodaSfGlyph.More, "更多", ink, onMore)
        }

        if (!compact) {
            Spacer(Modifier.height(26.dp))
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 15.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                if (onOpenQuality != null) {
                    DeckButton(CodaSfGlyph.AudioQuality, "音质切换", ink, onOpenQuality, selectedState = qualityMenuOpen)
                }
                if (onOpenComments != null) {
                    DeckButton(CodaSfGlyph.Comments, "评论", ink, onOpenComments, badge = commentBadge)
                }
                if (onOpenQueue != null) DeckButton(CodaSfGlyph.Queue, "播放队列", ink, onOpenQueue)
                DeckButton(CodaSfGlyph.More, "更多", ink, onMore)
            }
        }
    }
}

@Composable
private fun DeckButton(
    glyph: CodaSfGlyph,
    label: String,
    ink: Color,
    onClick: () -> Unit,
    size: Dp = 48.dp,
    iconSize: Dp = 26.dp,
    selectedState: Boolean? = null,
    badge: String = "",
) {
    Box(
        Modifier.size(size)
            .semantics {
                contentDescription = label
                if (selectedState != null) selected = selectedState
            }
            .iosTactileClickable(role = Role.Button, pressedScale = 0.88f, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (glyph == CodaSfGlyph.Pause) {
            // 两根实心柱按主播放三角的墨迹高度定标，保持同一光学中心。
            Canvas(Modifier.size(iconSize)) {
                val h = this.size.height * .69f
                val bar = Size(h * .31f, h)
                val radius = CornerRadius(h * .075f)
                for (dx in listOf(-.23f, .23f)) {
                    drawRoundRect(ink, Offset(center.x + dx * h - bar.width / 2, center.y - h / 2), bar, radius)
                }
            }
        } else {
            val tint = when {
                selectedState == true || glyph in listOf(CodaSfGlyph.Backward, CodaSfGlyph.Forward, CodaSfGlyph.Play) -> ink
                else -> ink.copy(alpha = .82f)
            }
            CodaSfIcon(glyph, tint = tint, size = if (selectedState == true) iconSize * 1.16f else iconSize)
        }
        if (badge.isNotEmpty()) {
            // 数字跟随评论图标的右上角，整组共用按压反馈。
            Text(
                badge, color = ink, fontSize = 9.sp, lineHeight = 11.sp, fontWeight = FontWeight.SemiBold,
                maxLines = 1, softWrap = false,
                modifier = Modifier.align(Alignment.CenterStart).offset(x = size / 2 + 10.dp, y = (-10).dp),
            )
        }
    }
}

private fun loopModeGlyph(mode: String): CodaSfGlyph = when {
    mode.contains("随机") -> CodaSfGlyph.Shuffle
    mode.contains("单曲") -> CodaSfGlyph.RepeatOne
    mode.contains("顺序") -> CodaSfGlyph.Sequence
    else -> CodaSfGlyph.RepeatAll
}

/** iOS Apple Music 风格清透液态玻璃「更多」紧凑上下文菜单：无全屏发黑遮罩、复用播放胶囊同套液态玻璃材质、分组清晰带纤细线性图标。 */
@Composable
internal fun BoxScope.PlaybackToolsOverlay(
    visible: Boolean,
    anchorTop: Boolean,
    mode: String,
    minutes: Int,
    qualityLabel: String,
    lyrics: Boolean,
    badge: String,
    queueSize: Int,
    onMode: () -> Unit,
    onTimer: () -> Unit,
    onQuality: () -> Unit,
    onLyrics: () -> Unit,
    onComments: () -> Unit,
    onQueue: () -> Unit,
    onClose: () -> Unit,
) {
    if (visible) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onClose,
                ),
        )
    }

    val alignment = if (anchorTop) Alignment.CenterEnd else Alignment.BottomEnd
    val pivot = if (anchorTop) TransformOrigin(0.92f, 0.15f) else TransformOrigin(0.92f, 1f)
    val outerPad = if (anchorTop) {
        Modifier.safeDrawingPadding().padding(end = 24.dp, top = 76.dp)
    } else {
        Modifier.safeDrawingPadding().padding(end = 24.dp, bottom = 78.dp)
    }

    AnimatedVisibility(
        visible = visible,
        modifier = Modifier.align(alignment).then(outerPad),
        enter = scaleIn(
            initialScale = 0.86f,
            transformOrigin = pivot,
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 400f),
        ) + fadeIn(tween(150)),
        exit = scaleOut(
            targetScale = 0.90f,
            transformOrigin = pivot,
            animationSpec = tween(130),
        ) + fadeOut(tween(115)),
    ) {
        Column(
            modifier = Modifier
                .width(232.dp)
                .drawBehind {
                    drawSoftCapsuleAmbientShadow(
                        left = 0f,
                        top = 0f,
                        width = size.width,
                        height = size.height,
                        cornerRadius = 22.dp.toPx(),
                        isLight = false,
                    )
                }
                .iosLiquidGlass(
                    cornerRadius = 22.dp,
                    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                    elevation = 16.dp,
                    isLight = false,
                    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                )
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
                .verticalScroll(rememberScrollState())
                .padding(vertical = 6.dp),
        ) {
            ContextMenuRow(
                glyph = loopModeGlyph(mode),
                title = "播放模式",
                value = mode,
                onClick = onMode,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Timer,
                title = "睡眠定时",
                value = if (minutes > 0) "${minutes} 分钟" else "关闭",
                onClick = onTimer,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.AudioQuality,
                title = "播放音质",
                value = qualityLabel.substringBefore(" · ").ifBlank { "默认" },
                onClick = onQuality,
            )

            // 精致分组隔带
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 4.dp)
                    .height(4.dp)
                    .background(Color.White.copy(alpha = 0.06f)),
            )

            ContextMenuRow(
                glyph = if (lyrics) CodaSfGlyph.AlbumCover else CodaSfGlyph.Lyrics,
                title = if (lyrics) "返回封面" else "歌词",
                value = "",
                onClick = onLyrics,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Comments,
                title = "评论",
                value = badge,
                onClick = onComments,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Queue,
                title = "播放队列",
                value = if (queueSize > 0) "$queueSize 首" else "",
                onClick = onQueue,
            )
        }
    }
}

@Composable
private fun MenuHairline() {
    HorizontalDivider(
        modifier = Modifier.padding(start = 44.dp, end = 14.dp),
        color = Color.White.copy(alpha = 0.10f),
        thickness = 0.5.dp,
    )
}

@Composable
private fun ContextMenuRow(
    glyph: CodaSfGlyph,
    title: String,
    value: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(44.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CodaSfIcon(
            glyph = glyph,
            tint = Color.White.copy(alpha = 0.88f),
            size = 16.5.dp,
        )
        Text(
            text = title,
            color = Color.White.copy(alpha = 0.96f),
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (value.isNotBlank()) {
            Text(
                text = value,
                color = Color.White.copy(alpha = 0.62f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Normal,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
