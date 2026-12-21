// Wear OS 安卓手表纯原生界面：流光表盘背景、Canvas 矢量播控、Media3 ExoPlayer 音频流与实时同步歌词。

package dev.codaomni.wear

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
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
            lyricSnippet = "离线腕表模式"
            return
        }
        val fetched = bridge.fetchRecommend()
        if (fetched.isNotEmpty()) {
            queue.setQueue(fetched, 0)
            currentSong = queue.currentSong
            lyricSnippet = "已同步 ${fetched.size} 首曲目"
        } else {
            lyricSnippet = "Bridge 在线 · 暂无推荐"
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

    val watchBrush = Brush.verticalGradient(
        colors = listOf(Color(0xFF191A20), Color(0xFF0A0B0E)),
    )

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(watchBrush)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = currentSong?.title ?: "Coda-Omni",
            color = Color.White,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(3.dp))
        Text(
            text = currentSong?.artistText ?: "Wear OS 原生腕表",
            color = Color.White.copy(alpha = 0.68f),
            fontSize = 11.sp,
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
        Spacer(modifier = Modifier.height(12.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                onClick = { if (queue.movePrevious() != null) playCurrentTrack() },
                modifier = Modifier.size(38.dp),
                colors = ButtonDefaults.buttonColors(backgroundColor = Color.White.copy(alpha = 0.14f)),
            ) {
                WearTransportGlyph(kind = "prev")
            }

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
                modifier = Modifier
                    .size(48.dp)
                    .border(
                        width = 1.1.dp,
                        brush = Brush.linearGradient(
                            colors = listOf(Color.White.copy(alpha = 0.78f), Color.White.copy(alpha = 0.1f), Color.White.copy(alpha = 0.48f)),
                        ),
                        shape = CircleShape,
                    ),
                colors = ButtonDefaults.buttonColors(backgroundColor = Color.White.copy(alpha = 0.2f)),
            ) {
                WearTransportGlyph(kind = if (isPlaying) "pause" else "play")
            }

            Button(
                onClick = { if (queue.moveNext(true) != null) playCurrentTrack() },
                modifier = Modifier.size(38.dp),
                colors = ButtonDefaults.buttonColors(backgroundColor = Color.White.copy(alpha = 0.14f)),
            ) {
                WearTransportGlyph(kind = "next")
            }
        }
    }
}

@Composable
private fun WearTransportGlyph(kind: String) {
    Canvas(modifier = Modifier.size(16.dp)) {
        val w = size.width
        val h = size.height
        when (kind) {
            "pause" -> {
                drawRoundRect(Color.White, Offset(w * 0.2f, h * 0.14f), Size(w * 0.22f, h * 0.72f), CornerRadius(3f, 3f))
                drawRoundRect(Color.White, Offset(w * 0.58f, h * 0.14f), Size(w * 0.22f, h * 0.72f), CornerRadius(3f, 3f))
            }
            "play" -> {
                val p = Path().apply {
                    moveTo(w * 0.30f, h * 0.14f)
                    lineTo(w * 0.86f, h * 0.5f)
                    lineTo(w * 0.30f, h * 0.86f)
                    close()
                }
                drawPath(p, Color.White)
            }
            "prev" -> {
                drawRoundRect(Color.White, Offset(w * 0.15f, h * 0.18f), Size(w * 0.14f, h * 0.64f), CornerRadius(2f, 2f))
                val p = Path().apply {
                    moveTo(w * 0.85f, h * 0.18f)
                    lineTo(w * 0.34f, h * 0.5f)
                    lineTo(w * 0.85f, h * 0.82f)
                    close()
                }
                drawPath(p, Color.White)
            }
            else -> {
                drawRoundRect(Color.White, Offset(w * 0.71f, h * 0.18f), Size(w * 0.14f, h * 0.64f), CornerRadius(2f, 2f))
                val p = Path().apply {
                    moveTo(w * 0.15f, h * 0.18f)
                    lineTo(w * 0.66f, h * 0.5f)
                    lineTo(w * 0.15f, h * 0.82f)
                    close()
                }
                drawPath(p, Color.White)
            }
        }
    }
}
