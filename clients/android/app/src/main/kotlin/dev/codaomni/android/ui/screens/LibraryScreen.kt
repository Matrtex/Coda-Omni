// Android 音乐库与听歌统计页视图：展示听歌报告三联统计卡片与我喜欢的音乐列表。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.ReportStatCard
import dev.codaomni.android.ui.components.TrackLazyList
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.SongModel

@Composable
fun LibraryScreen(
    records: List<ListeningRecordModel>,
    likedTracks: List<SongModel>,
    activeSongKey: String?,
    onPlayLikedIndex: (Int) -> Unit,
) {
    val report = ListeningReportModel.build(records)
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        ReportStatCard("播放次", "${report.totalPlays}", Modifier.weight(1f))
        ReportStatCard("分钟", "${report.totalMinutes}", Modifier.weight(1f))
        ReportStatCard("常听", report.topArtist, Modifier.weight(1f))
    }
    Spacer(modifier = Modifier.height(18.dp))
    Text("我喜欢的音乐 (${likedTracks.size})", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 18.sp)
    Spacer(modifier = Modifier.height(10.dp))
    TrackLazyList(likedTracks, activeSongKey, onPlay = onPlayLikedIndex)
}
