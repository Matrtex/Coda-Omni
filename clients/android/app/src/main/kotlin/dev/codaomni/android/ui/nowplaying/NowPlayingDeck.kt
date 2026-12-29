// 音乐大屏无胶囊裸控播控台（全面对齐图 1：移除怪异胶囊底板，采用封面点缀色音质标、液态玻璃模糊变色图标与底栏三入口）。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.PaneDialog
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
    onOpenLyrics: (() -> Unit)? = null,
    onOpenOutput: (() -> Unit)? = null,
    onOpenQueue: (() -> Unit)? = null,
    onOpenComments: (() -> Unit)? = null,
    commentBadge: String = "",
) {
    Column(
        modifier = if (compact) {
            Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(horizontal = 4.dp, vertical = 2.dp)
        } else {
            Modifier.fillMaxWidth()
        },
    ) {
        // 1. 极细晶透水滴进度条（封面主色柔光填充）
        FluidThinScrubber(
            fraction = fraction,
            trackBgColor = Color.White.copy(alpha = 0.22f),
            trackFillColor = accentPalette.scrubberFill,
            onScrubStartOrMove = onPreview,
            onScrubEnd = onCommit,
            onCancel = onCancel,
        )

        // 2. 时间轴与居中封面点缀色音质标（复刻图 1：左已播时间 · 中封面点缀音质 · 右剩余时间）
        Row(
            modifier = Modifier.fillMaxWidth().padding(top = 1.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = MusicFormatters.formatDuration(elapsed),
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
            Row(
                modifier = Modifier
                    .clip(IosSquircleShape(99.dp))
                    .then(
                        if (onQuality == null) Modifier else Modifier.clickable(onClickLabel = "切换播放音质", onClick = onQuality),
                    )
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.AudioQuality,
                    tint = accentPalette.textAccent,
                    size = 12.dp,
                )
                Text(
                    text = quality.ifBlank { "无损原声" },
                    color = accentPalette.textAccent,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Text(
                text = "-${MusicFormatters.formatDuration(remaining)}",
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }

        Spacer(Modifier.height(if (compact) 4.dp else 14.dp))

        // 3. 主三键播控（零胶囊底板，通透纯色/微染液态光泽）
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = if (compact) Arrangement.SpaceBetween else Arrangement.SpaceEvenly,
        ) {
            if (compact) {
                Spacer(Modifier.size(40.dp))
            }
            IconButton(onClick = onPrev, modifier = Modifier.size(if (compact) 44.dp else 54.dp)) {
                CodaSfIcon(CodaSfGlyph.Backward, contentDescription = "上一首", tint = accentPalette.iconTint, size = if (compact) 25.dp else 30.dp)
            }
            IconButton(onClick = onPlay, modifier = Modifier.size(if (compact) 52.dp else 68.dp)) {
                CodaSfIcon(
                    if (playing) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                    contentDescription = if (playing) "暂停" else "播放",
                    tint = Color.White,
                    size = if (compact) 32.dp else 40.dp,
                )
            }
            IconButton(onClick = onNext, modifier = Modifier.size(if (compact) 44.dp else 54.dp)) {
                CodaSfIcon(CodaSfGlyph.Forward, contentDescription = "下一首", tint = accentPalette.iconTint, size = if (compact) 25.dp else 30.dp)
            }
            if (compact) {
                IconButton(onClick = onMore, modifier = Modifier.size(40.dp)) {
                    CodaSfIcon(CodaSfGlyph.More, contentDescription = "更多", tint = accentPalette.iconTint, size = 18.dp)
                }
            }
        }

        // 4. 竖屏底栏功能图标带（对齐图 1：左歌词 · 中音频输出主色点缀 · 右评论/队列/更多，液态玻璃模糊变色）
        if (!compact && (onOpenLyrics != null || onOpenOutput != null || onOpenQueue != null)) {
            Spacer(Modifier.height(18.dp))
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                if (onOpenLyrics != null) {
                    NowPlayingGlassIconOrb(
                        glyph = CodaSfGlyph.Lyrics,
                        contentDescription = "歌词",
                        palette = accentPalette,
                        onClick = onOpenLyrics,
                        size = 40.dp,
                        iconSize = 18.dp,
                    )
                }
                if (onOpenOutput != null) {
                    NowPlayingGlassIconOrb(
                        glyph = CodaSfGlyph.Headphones,
                        contentDescription = "音频输出",
                        palette = accentPalette,
                        onClick = onOpenOutput,
                        size = 40.dp,
                        iconSize = 18.dp,
                        active = true,
                    )
                }
                if (onOpenComments != null) {
                    Box(contentAlignment = Alignment.Center) {
                        NowPlayingGlassIconOrb(
                            glyph = CodaSfGlyph.Comments,
                            contentDescription = "评论",
                            palette = accentPalette,
                            onClick = onOpenComments,
                            size = 40.dp,
                            iconSize = 18.dp,
                        )
                        if (commentBadge.isNotEmpty()) {
                            Text(
                                text = commentBadge,
                                color = Color.White,
                                fontSize = 8.5.sp,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .clip(IosSquircleShape(99.dp))
                                    .background(accentPalette.dissolveBottom.copy(alpha = 0.88f))
                                    .padding(horizontal = 4.dp, vertical = 1.dp),
                            )
                        }
                    }
                }
                if (onOpenQueue != null) {
                    NowPlayingGlassIconOrb(
                        glyph = CodaSfGlyph.Queue,
                        contentDescription = "播放队列",
                        palette = accentPalette,
                        onClick = onOpenQueue,
                        size = 40.dp,
                        iconSize = 18.dp,
                    )
                }
                NowPlayingGlassIconOrb(
                    glyph = CodaSfGlyph.More,
                    contentDescription = "更多",
                    palette = accentPalette,
                    onClick = onMore,
                    size = 40.dp,
                    iconSize = 18.dp,
                )
            }
        } else if (!compact) {
            // 独立单测直接调用 NowPlayingDeck 时仍保留“更多”入口可达
            Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                IconButton(onClick = onMore) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.More,
                        tint = accentPalette.iconTint,
                        size = 18.dp,
                        contentDescription = "更多",
                        modifier = Modifier.semantics { contentDescription = "更多" },
                    )
                }
            }
        }
    }
}

@Composable
internal fun PlaybackTools(
    mode: String,
    minutes: Int,
    output: String,
    lyrics: Boolean,
    badge: String,
    queueSize: Int,
    onMode: () -> Unit,
    onTimer: () -> Unit,
    onOutput: () -> Unit,
    onLyrics: () -> Unit,
    onComments: () -> Unit,
    onQueue: () -> Unit,
    onClose: () -> Unit,
) {
    PaneDialog(onDismissRequest = onClose) {
        Column(
            modifier = Modifier.widthIn(max = 360.dp).fillMaxWidth().clip(IosSquircleShape(24.dp))
                .background(Color(0xEB1A1D26)).verticalScroll(rememberScrollState()).padding(vertical = 10.dp),
        ) {
            ToolRow("播放模式", mode, onMode)
            ToolRow("睡眠定时", if (minutes > 0) "剩余 $minutes 分钟" else "关闭", onTimer)
            ToolRow("音频输出", output, onOutput)
            ToolRow(if (lyrics) "返回封面" else "歌词", "", onLyrics)
            ToolRow("评论", badge, onComments)
            ToolRow("播放队列", queueSize.toString(), onQueue)
        }
    }
}

@Composable
private fun ToolRow(title: String, value: String, action: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().clickable(onClick = action).padding(horizontal = 22.dp, vertical = 15.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Medium)
            if (value.isNotBlank()) Text(value, color = Color.White.copy(alpha = 0.76f), fontSize = 13.sp)
        }
    }
}
