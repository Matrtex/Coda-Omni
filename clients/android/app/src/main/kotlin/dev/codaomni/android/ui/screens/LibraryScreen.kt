// Android 音乐库与听歌统计页视图：展示听歌报告三联统计卡片与我喜欢的音乐列表（全面适配深浅液态玻璃规范）。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.ReportStatCard
import dev.codaomni.android.ui.components.TrackLazyList
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageTopInset
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.SongModel

@Composable
fun LibraryScreen(
    records: List<ListeningRecordModel>,
    likedTracks: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    onPlayLikedIndex: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val report = ListeningReportModel.build(records)

    val topInset = rememberPageTopInset()
    Column(modifier = Modifier.fillMaxSize().padding(top = topInset)) {
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            ReportStatCard("播放次", "${report.totalPlays}", isLight = isLight, modifier = Modifier.weight(1f))
            ReportStatCard("分钟", "${report.totalMinutes}", isLight = isLight, modifier = Modifier.weight(1f))
            ReportStatCard("常听", report.topArtist, isLight = isLight, modifier = Modifier.weight(1f))
        }
        Spacer(modifier = Modifier.height(18.dp))
        Text(
            text = "我喜欢的音乐 (${likedTracks.size})",
            color = spec.foregroundInk,
            fontWeight = FontWeight.Bold,
            fontSize = 18.sp,
        )
        Spacer(modifier = Modifier.height(10.dp))
        if (likedTracks.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(
                        cornerRadius = 18.dp,
                        tintAlpha = if (isLight) 0.80f else 0.34f,
                        elevation = if (isLight) 8.dp else 6.dp,
                        isLight = isLight,
                    )
                    .padding(horizontal = 18.dp, vertical = 22.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = "还没有收藏的曲目",
                    color = spec.foregroundInk,
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = "在正在播放页点击心形图标，或在平台页同步个人喜欢曲目即可汇集于此。",
                    color = spec.secondaryInk,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
            }
        } else {
            TrackLazyList(
                songs = likedTracks,
                activeSongKey = activeSongKey,
                isPlaying = isPlaying,
                isLight = isLight,
                onPlay = onPlayLikedIndex,
                onEnqueueNext = onEnqueueNext,
            )
        }
    }
}
