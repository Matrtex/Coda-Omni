// Wear OS 安卓手表纯原生界面：圆形表盘自适应播控、Bridge 队列同步与微型同步歌词。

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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch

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
    val scope = rememberCoroutineScope()
    val bridge = remember { BridgeApiClient() }
    val queue = remember { QueueController() }
    var isPlaying by remember { mutableStateOf(false) }
    var currentSong by remember { mutableStateOf<SongModel?>(queue.currentSong) }
    var lyricSnippet by remember { mutableStateOf("正在同步 Bridge 曲库...") }

    suspend fun syncQueueFromBridge() {
        val online = bridge.checkHealth()
        if (!online) {
            lyricSnippet = "离线腕表模式 · 请启动手机端 Bridge"
            return
        }
        val fetched = bridge.fetchRecommend()
        if (fetched.isNotEmpty()) {
            queue.setQueue(fetched, 0)
            currentSong = queue.currentSong
            lyricSnippet = "已同步 ${fetched.size} 首推荐曲目"
        } else {
            lyricSnippet = "Bridge 在线 · 暂无推荐曲目"
        }
    }

    LaunchedEffect(Unit) {
        syncQueueFromBridge()
    }

    val watchBrush = Brush.radialGradient(
        colors = listOf(Color(0xFF342254), Color(0xFF0E0F16)),
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(watchBrush)
            .padding(horizontal = 16.dp, vertical = 16.dp),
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
        Spacer(modifier = Modifier.height(6.dp))
        Text(
            text = lyricSnippet,
            color = Color.White.copy(alpha = 0.85f),
            fontSize = 11.sp,
            maxLines = 2,
            textAlign = TextAlign.Center,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(modifier = Modifier.height(10.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                onClick = {
                    currentSong = queue.movePrevious()
                    if (currentSong != null) lyricSnippet = currentSong!!.artistText
                },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) {
                Text("‹", fontSize = 16.sp)
            }
            Button(
                onClick = {
                    if (queue.allTracks.isEmpty()) {
                        scope.launch { syncQueueFromBridge() }
                    } else {
                        isPlaying = !isPlaying
                        lyricSnippet = if (isPlaying) "正在播放 · 腕表播控已激活" else "已暂停"
                    }
                },
                colors = ButtonDefaults.primaryButtonColors(backgroundColor = Color(0xFFFC3C44)),
            ) {
                Text(if (isPlaying) "停" else "播", color = Color.White, fontWeight = FontWeight.Bold)
            }
            Button(
                onClick = {
                    currentSong = queue.moveNext(true)
                    if (currentSong != null) lyricSnippet = currentSong!!.artistText
                },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) {
                Text("›", fontSize = 16.sp)
            }
        }
    }
}
