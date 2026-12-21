// Android 主页视图：展示编辑精选横滑卡片、为你挑选曲目列表或零配置空态平台接入引导。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.AppleMusicEditorialRow
import dev.codaomni.android.ui.components.TrackLazyList
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.SongModel

@Composable
fun HomeScreen(
    localTracks: List<SongModel>,
    recommendTracks: List<SongModel>,
    activeSongKey: String?,
    onPlayTracks: (List<SongModel>, Int) -> Unit,
    onOpenPlatforms: () -> Unit,
    onImportLocalAudio: () -> Unit,
) {
    val merged = localTracks + recommendTracks
    if (merged.isEmpty()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .iosLiquidGlass(cornerRadius = 20.dp, tintAlpha = 0.16f, elevation = 8.dp)
                .padding(horizontal = 24.dp, vertical = 40.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.36f), modifier = Modifier.size(34.dp))
            Spacer(modifier = Modifier.height(10.dp))
            Text("选择你要接入的音乐平台", color = Color.White, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            Spacer(modifier = Modifier.height(6.dp))
            Text("接入后即可免登录使用访客音源，也可扫码登录同步歌单或导入本机无损音频", color = Color.White.copy(alpha = 0.62f), fontSize = 12.5.sp)
            Spacer(modifier = Modifier.height(18.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(
                    onClick = onOpenPlatforms,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                ) {
                    Text("平台与账号")
                }
                Button(
                    onClick = onImportLocalAudio,
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A)),
                ) {
                    Text("导入本地音频")
                }
            }
        }
    } else {
        Text("为你精选", color = Color.White, fontSize = 19.sp, fontWeight = FontWeight.Bold)
        Spacer(modifier = Modifier.height(10.dp))
        AppleMusicEditorialRow(merged) { idx -> onPlayTracks(merged, idx) }
        Spacer(modifier = Modifier.height(18.dp))
        Text("为你挑选", color = Color.White, fontSize = 19.sp, fontWeight = FontWeight.Bold)
        Spacer(modifier = Modifier.height(8.dp))
        TrackLazyList(merged, activeSongKey) { idx -> onPlayTracks(merged, idx) }
    }
}
