// Wear OS 安卓手表纯原生界面：接入真正 Media3 ExoPlayer 音频流播放、Bridge 同步与实时同步歌词滚动。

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
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import androidx.wear.compose.material.Button
import androidx.wear.compose.material.ButtonDefaults
import androidx.wear.compose.material.MaterialTheme
import androidx.wear.compose.material.Text
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.delay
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
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val bridge = remember { BridgeApiClient() }
    val queue = remember { QueueController() }
    val exoPlayer = remember { ExoPlayer.Builder(context).build() }

    var isPlaying by remember { mutableStateOf(false) }
    var currentSong by remember { mutableStateOf<SongModel?>(null) }
    var lyrics by remember { mutableStateOf<List<LyricLineModel>>(emptyList()) }
    var lyricSnippet by remember { mutableStateOf("正在连接自托管 Bridge...") }

    fun playCurrentTrack() {
        val song = queue.currentSong ?: return
        currentSong = song
        lyrics = emptyList()
        lyricSnippet = "正在解析音源..."
        scope.launch {
            val resolved = bridge.resolveAudio(song)
            if (resolved == null) {
                isPlaying = false
                lyricSnippet = "未获取到音频流"
                return@launch
            }
            exoPlayer.setMediaItem(MediaItem.fromUri(resolved.first))
            exoPlayer.prepare()
            exoPlayer.play()
            isPlaying = true
            lyricSnippet = "${song.artistText} · ${resolved.second}"

            val (lrc, trans, roman) = bridge.resolveLyrics(song)
            if (!lrc.isNullOrBlank()) {
                lyrics = LyricParser.parseLrc(lrc, trans, roman)
            }
        }
    }

    suspend fun syncQueueFromBridge() {
        val online = bridge.checkHealth()
        if (!online) {
            lyricSnippet = "离线腕表模式 · 请启动 Bridge"
            return
        }
        val fetched = bridge.fetchRecommend()
        if (fetched.isNotEmpty()) {
            queue.setQueue(fetched, 0)
            currentSong = queue.currentSong
            lyricSnippet = "已同步 ${fetched.size} 首曲目 · 点播聆听"
        } else {
            lyricSnippet = "Bridge 在线 · 暂无推荐曲目"
        }
    }

    DisposableEffect(exoPlayer) {
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(state: Int) {
                if (state == Player.STATE_ENDED) {
                    if (queue.moveNext(manual = false) != null) playCurrentTrack() else isPlaying = false
                }
            }
        }
        exoPlayer.addListener(listener)
        onDispose {
            exoPlayer.removeListener(listener)
            exoPlayer.release()
        }
    }

    LaunchedEffect(Unit) {
        syncQueueFromBridge()
    }

    LaunchedEffect(exoPlayer) {
        while (true) {
            isPlaying = exoPlayer.isPlaying
            if (exoPlayer.isPlaying && lyrics.isNotEmpty()) {
                val idx = LyricParser.findActiveIndex(lyrics, exoPlayer.currentPosition.coerceAtLeast(0L))
                if (idx in lyrics.indices) {
                    lyricSnippet = lyrics[idx].text
                }
            }
            delay(300L)
        }
    }

    val watchBrush = Brush.radialGradient(colors = listOf(Color(0xFF342254), Color(0xFF0E0F16)))

    Column(
        modifier = Modifier.fillMaxSize().background(watchBrush).padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text("Coda-Omni", color = Color(0xFFFC3C44), fontSize = 11.sp, fontWeight = FontWeight.SemiBold)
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
            color = Color.White.copy(alpha = 0.88f),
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
                onClick = { if (queue.movePrevious() != null) playCurrentTrack() },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) { Text("‹", fontSize = 16.sp) }
            Button(
                onClick = {
                    if (queue.allTracks.isEmpty()) {
                        scope.launch { syncQueueFromBridge() }
                    } else if (exoPlayer.mediaItemCount == 0) {
                        playCurrentTrack()
                    } else if (exoPlayer.isPlaying) {
                        exoPlayer.pause()
                        isPlaying = false
                    } else {
                        exoPlayer.play()
                        isPlaying = true
                    }
                },
                colors = ButtonDefaults.primaryButtonColors(backgroundColor = Color(0xFFFC3C44)),
            ) { Text(if (isPlaying) "停" else "播", color = Color.White, fontWeight = FontWeight.Bold) }
            Button(
                onClick = { if (queue.moveNext(true) != null) playCurrentTrack() },
                colors = ButtonDefaults.secondaryButtonColors(),
            ) { Text("›", fontSize = 16.sp) }
        }
    }
}
