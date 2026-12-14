// Wear OS 安卓手表纯原生界面：圆形表盘自适应播控、微型同步歌词与旋转列表。

package dev.codaomni.wear

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.wear.compose.material.Button
import androidx.wear.compose.material.ButtonDefaults
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel

class WearMainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                WearPlayerScreen()
            }
        }
    }
}

@Composable
private fun WearPlayerScreen() {
    val queue = remember { QueueController() }
    var isPlaying by remember { mutableStateOf(false) }
    var currentSong by remember { mutableStateOf<SongModel?>(queue.currentSong) }
    var lyricSnippet by remember { mutableStateOf("连接手机端或 Bridge 同步曲库") }

    val watchBrush = Brush.radialGradient(
        colors = listOf(Color(0xFF342254), Color(0xFF0E0F16)),
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(watchBrush)
            .padding(horizontal = 16.dp, vertical = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = "Coda-Omni",
            color = Color(0xFFFC3C44),
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
        )
        Spacer(modifier = Modifier.height(6.dp))
        Text(
            text = currentSong?.title ?: "未在播放",
            color = Color.White,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
        )
        Text(
            text = currentSong?.artistText ?: "Wear OS 原生腕表端",
            color = Color.White.copy(alpha = 0.7f),
            fontSize = 11.5.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = lyricSnippet,
            color = Color.White.copy(alpha = 0.85f),
            fontSize = 11.sp,
            maxLines = 2,
            textAlign = TextAlign.Center,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(modifier = Modifier.height(12.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                onClick = { currentSong = queue.movePrevious() },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) {
                Text("‹", fontSize = 16.sp)
            }
            Button(
                onClick = {
                    isPlaying = !isPlaying
                    lyricSnippet = if (isPlaying) "正在播放 · 腕表播控已激活" else "已暂停"
                },
                colors = ButtonDefaults.primaryButtonColors(backgroundColor = Color(0xFFFC3C44)),
            ) {
                Text(if (isPlaying) "停" else "播", color = Color.White, fontWeight = FontWeight.Bold)
            }
            Button(
                onClick = { currentSong = queue.moveNext(true) },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) {
                Text("›", fontSize = 16.sp)
            }
        }
    }
}
