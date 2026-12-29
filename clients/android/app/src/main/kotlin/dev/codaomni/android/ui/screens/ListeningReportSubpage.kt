// 听歌报告二级页：展示本地播放次数、时长、常听歌手、活跃时段与最近播放足迹。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.IndexHeading
import dev.codaomni.android.ui.components.IndexRadii
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.ProfileSubpageHeader
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.components.groupPaper
import dev.codaomni.android.ui.components.indexMuted
import dev.codaomni.android.ui.components.platformAccent
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.SongModel

@Composable
internal fun ListeningReportSubpage(
    records: List<ListeningRecordModel>,
    recentTracks: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onBack: () -> Unit,
    onPlayTrack: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
) {
    val report = remember(records) { ListeningReportModel.build(records) }
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()

    val readableWidth = dev.codaomni.android.LocalPane.current.readableWidth
    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(modifier = Modifier.fillMaxHeight().widthIn(max = readableWidth).fillMaxWidth()) {
            ProfileSubpageHeader("听歌报告", isLight, spec, onBack)
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 12.dp, bottom = bottomInset + 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            item(key = "report-overview") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    IndexHeading(1, "听歌概览", spec, "${report.totalPlays} PLAYS")
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        ReportMetricTile("累计播放", "${report.totalPlays} 次", spec, Modifier.weight(1f))
                        ReportMetricTile("听歌时长", "${report.totalMinutes} 分钟", spec, Modifier.weight(1f))
                        ReportMetricTile("听过曲目", "${report.uniqueSongs} 首", spec, Modifier.weight(1f))
                    }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(IndexRadii.GroupCard))
                            .background(spec.groupPaper)
                            .padding(horizontal = 16.dp),
                    ) {
                        SettingsActionRow(
                            label = "最常听歌手",
                            value = report.topArtist,
                            spec = spec,
                            valueColor = if (report.totalPlays > 0) spec.platformAccent else spec.indexMuted,
                            showChevron = false,
                            onClick = null,
                        )
                        SettingsGroupDivider(spec)
                        SettingsActionRow(
                            label = "最活跃时段",
                            value = if (report.totalPlays > 0) "${report.peakHour}:00" else "暂无",
                            spec = spec,
                            showChevron = false,
                            onClick = null,
                        )
                    }
                }
            }
            item(key = "report-recent-heading") {
                IndexHeading(2, "最近听过", spec, "${recentTracks.size} TRACKS")
            }
            if (recentTracks.isEmpty()) {
                item(key = "report-empty") {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(IndexRadii.GroupCard))
                            .background(spec.groupPaper)
                            .padding(horizontal = 18.dp, vertical = 20.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text("暂无听歌记录", color = spec.foregroundInk, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
                        Text("收听任意歌曲后，这里会自动统计你的听歌偏好与播放足迹。", color = spec.indexMuted, fontSize = 13.sp, lineHeight = 19.sp)
                    }
                }
            } else {
                itemsIndexed(recentTracks, key = { idx, s -> "report-${s.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTrack(idx) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        showDivider = idx + 1 < recentTracks.size,
                    )
                }
            }
        }
        }
    }
}

@Composable
private fun ReportMetricTile(
    label: String,
    value: String,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(IosSquircleShape(IndexRadii.MediumCard))
            .background(spec.groupPaper)
            .padding(horizontal = 12.dp, vertical = 14.dp),
        horizontalAlignment = Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Text(
            text = value,
            color = spec.foregroundInk,
            fontSize = 17.sp,
            fontWeight = FontWeight.Bold,
            fontFamily = FontFamily.Monospace,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = label,
            color = spec.indexMuted,
            fontSize = 12.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
