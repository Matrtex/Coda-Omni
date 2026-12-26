// 横竖屏共用的精简播放台与单层工具菜单。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.window.Dialog
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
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
) {
    Column(
        modifier = if (compact) Modifier.widthIn(max = 720.dp).fillMaxWidth()
            .iosLiquidGlass(cornerRadius = 24.dp, tintAlpha = 0.36f, elevation = 18.dp, isLight = false)
            .padding(horizontal = 12.dp, vertical = 3.dp) else Modifier.fillMaxWidth(),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(MusicFormatters.formatDuration(elapsed), color = Color.White, fontSize = 11.sp, maxLines = 1)
            Box(Modifier.weight(1f)) {
                FluidThinScrubber(
                    fraction = fraction, onScrubStartOrMove = onPreview, onScrubEnd = onCommit, onCancel = onCancel,
                )
            }
            Text("-${MusicFormatters.formatDuration(remaining)}", color = Color.White, fontSize = 11.sp, maxLines = 1)
        }
        Row(
            modifier = Modifier.fillMaxWidth().padding(vertical = if (compact) 0.dp else 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            QualityPillTrigger(quality, onQuality, Modifier.weight(1f))
            IconButton(onClick = onPrev) {
                CodaSfIcon(CodaSfGlyph.Backward, contentDescription = "上一首", tint = Color.White, size = 26.dp)
            }
            IconButton(onClick = onPlay, modifier = Modifier.size(if (compact) 48.dp else 62.dp)) {
                CodaSfIcon(
                    if (playing) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                    contentDescription = if (playing) "暂停" else "播放", tint = Color.White, size = 34.dp,
                )
            }
            IconButton(onClick = onNext) {
                CodaSfIcon(CodaSfGlyph.Forward, contentDescription = "下一首", tint = Color.White, size = 26.dp)
            }
            Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
                IconButton(onClick = onMore) {
                    Text("•••", color = Color.White, maxLines = 1, fontSize = 16.sp,
                        modifier = Modifier.semantics { contentDescription = "更多" })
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
    Dialog(onDismissRequest = onClose) {
        Column(
            modifier = Modifier.widthIn(max = 360.dp).fillMaxWidth().clip(IosSquircleShape(24.dp))
                .background(Color(0xFF22242C)).verticalScroll(rememberScrollState()).padding(vertical = 10.dp),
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
        Text(title, color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.Medium)
        Spacer(Modifier.weight(1f))
        Text(value, color = Color.White.copy(alpha = 0.76f), fontSize = 13.sp, maxLines = 1,
            softWrap = false, overflow = TextOverflow.Ellipsis)
    }
}
