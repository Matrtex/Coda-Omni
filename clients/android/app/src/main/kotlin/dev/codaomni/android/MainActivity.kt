// Android 原生客户端主 Activity（Jetpack Compose 液态玻璃质感导航 + Media3 ExoPlayer 绑定）。

package dev.codaomni.android

import android.content.ComponentName
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import dev.codaomni.android.ui.NowPlayingScreen
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF0C0D12)) {
                CodaOmniAndroidApp()
            }
        }
    }
}

@Composable
private fun CodaOmniAndroidApp() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val bridge = remember { BridgeApiClient() }
    val queue = remember { QueueController() }

    var mediaController by remember { mutableStateOf<MediaController?>(null) }
    var activeTab by remember { mutableStateOf("home") }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    var bridgeOnline by remember { mutableStateOf(false) }
    var currentSong by remember { mutableStateOf<SongModel?>(null) }
    var isPlaying by remember { mutableStateOf(false) }
    var positionMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var qualityLabel by remember { mutableStateOf("标准") }
    var searchKeyword by remember { mutableStateOf("") }
    var lyrics by remember { mutableStateOf<List<LyricLineModel>>(emptyList()) }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val searchResults = remember { mutableStateListOf<SongModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }

    // 绑定 Media3 后台播放服务
    LaunchedEffect(Unit) {
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({ mediaController = future.get() }, MoreExecutors.directExecutor())

        bridgeOnline = bridge.checkHealth()
        if (bridgeOnline) {
            plugins.clear()
            plugins.addAll(bridge.listPlugins())
        }
    }

    // 定期同步进度与歌词游标
    LaunchedEffect(mediaController) {
        while (true) {
            mediaController?.let { ctrl ->
                isPlaying = ctrl.isPlaying
                positionMs = ctrl.currentPosition.coerceAtLeast(0L)
                if (ctrl.duration > 0L) durationMs = ctrl.duration
            }
            delay(200L)
        }
    }

    fun playSongList(songs: List<SongModel>, startIndex: Int) {
        queue.setQueue(songs, startIndex)
        val song = queue.currentSong ?: return
        currentSong = song
        scope.launch {
            val playUri = if (!song.localUri.isNullOrBlank()) {
                qualityLabel = "无损 · 本地文件"
                Uri.parse(song.localUri)
            } else {
                val resolved = bridge.resolveAudio(song) ?: return@launch
                qualityLabel = resolved.second
                Uri.parse(resolved.first)
            }
            val item = MediaItem.Builder()
                .setUri(playUri)
                .setMediaMetadata(
                    MediaMetadata.Builder()
                        .setTitle(song.title)
                        .setArtist(song.artistText)
                        .build()
                )
                .build()
            mediaController?.apply {
                setMediaItem(item)
                prepare()
                play()
            }
            val (lrc, trans) = bridge.resolveLyrics(song)
            lyrics = if (!lrc.isNullOrBlank()) LyricParser.parseLrc(lrc, trans) else emptyList()
        }
    }

    val audioPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        uris.forEachIndexed { idx, uri ->
            val name = uri.lastPathSegment?.substringAfterLast('/') ?: "本地音轨 ${idx + 1}"
            localTracks.add(
                0,
                SongModel(
                    id = "android-${System.currentTimeMillis()}-$idx",
                    sourceId = "local",
                    title = name.substringBeforeLast('.'),
                    artistText = "本机音频",
                    localUri = uri.toString(),
                )
            )
        }
    }

    if (nowPlayingOpen && currentSong != null) {
        val activeIdx = LyricParser.findActiveIndex(lyrics, positionMs)
        NowPlayingScreen(
            song = currentSong!!,
            isPlaying = isPlaying,
            positionMs = positionMs,
            durationMs = durationMs,
            qualityLabel = qualityLabel,
            lyrics = lyrics,
            activeLyricIndex = activeIdx,
            onDismiss = { nowPlayingOpen = false },
            onTogglePlay = {
                mediaController?.let { if (it.isPlaying) it.pause() else it.play() }
            },
            onPrev = {
                queue.movePrevious()?.let { playSongList(queue.allTracks, queue.allTracks.indexOf(it)) }
            },
            onNext = {
                queue.moveNext(true)?.let { playSongList(queue.allTracks, queue.allTracks.indexOf(it)) }
            },
            onSeek = { mediaController?.seekTo(it) },
        )
        return
    }

    Scaffold(
        containerColor = Color(0xFF0C0D12),
        bottomBar = {
            Column {
                // 底部 64dp 悬浮圆角迷你播放条
                currentSong?.let { song ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 6.dp)
                            .height(64.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(Color(0xD6191C28))
                            .clickable { nowPlayingOpen = true }
                            .padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(song.title, color = Color.White, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("${song.artistText} · $qualityLabel", color = Color.White.copy(alpha = 0.65f), fontSize = 12.sp, maxLines = 1)
                        }
                        Button(
                            onClick = { mediaController?.let { if (it.isPlaying) it.pause() else it.play() } },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
                        ) {
                            Text(if (isPlaying) "暂停" else "播放", color = Color.White)
                        }
                    }
                }

                NavigationBar(containerColor = Color(0xE6141620)) {
                    listOf("home" to "推荐", "search" to "搜索", "library" to "音乐库", "plugins" to "插件").forEach { (id, label) ->
                        NavigationBarItem(
                            selected = activeTab == id,
                            onClick = { activeTab = id },
                            icon = { Text(label.take(1), color = if (activeTab == id) Color(0xFFFC3C44) else Color.White) },
                            label = { Text(label, color = if (activeTab == id) Color(0xFFFC3C44) else Color.White.copy(alpha = 0.7f)) },
                        )
                    }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 20.dp, vertical = 16.dp),
        ) {
            Text(
                text = when (activeTab) {
                    "search" -> "聚合搜索"
                    "library" -> "本地与音乐库"
                    "plugins" -> "插件中心 (.codaplugin)"
                    else -> "Coda-Omni"
                },
                color = Color.White,
                fontSize = 26.sp,
                fontWeight = FontWeight.Bold,
            )
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = if (bridgeOnline) "纯原生 Android 客户端 · 桥接服务在线（${plugins.size} 个插件）" else "纯原生 Android 离线模式 · 不内置第三方平台插件",
                color = Color.White.copy(alpha = 0.65f),
                fontSize = 12.5.sp,
            )
            Spacer(modifier = Modifier.height(16.dp))

            when (activeTab) {
                "search" -> {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(
                            value = searchKeyword,
                            onValueChange = { searchKeyword = it },
                            placeholder = { Text("搜索歌曲或歌手...") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                        )
                        Button(
                            onClick = {
                                scope.launch {
                                    searchResults.clear()
                                    if (bridgeOnline) searchResults.addAll(bridge.aggregateSearchSongs(searchKeyword))
                                }
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
                        ) {
                            Text("搜索")
                        }
                    }
                    Spacer(modifier = Modifier.height(12.dp))
                    TrackLazyList(searchResults) { idx -> playSongList(searchResults, idx) }
                }

                "plugins" -> {
                    Text(
                        text = "Coda-Omni 严守纯净宿主原则，不内置或发布任何第三方音乐平台插件。已安装插件列表如下：",
                        color = Color.White.copy(alpha = 0.75f),
                        fontSize = 13.sp,
                    )
                    Spacer(modifier = Modifier.height(12.dp))
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        itemsIndexed(plugins) { _, p ->
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(Color.White.copy(alpha = 0.08f))
                                    .padding(14.dp),
                            ) {
                                Text("${p.name} v${p.version}", color = Color.White, fontWeight = FontWeight.SemiBold)
                                Text("状态：${if (p.active) "运行中" else "未激活"} · ${p.mode}", color = Color.White.copy(alpha = 0.65f), fontSize = 12.sp)
                            }
                        }
                    }
                }

                else -> {
                    Button(
                        onClick = { audioPicker.launch(arrayOf("audio/*")) },
                        colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
                    ) {
                        Text("导入本机离线音频")
                    }
                    Spacer(modifier = Modifier.height(14.dp))
                    TrackLazyList(localTracks) { idx -> playSongList(localTracks, idx) }
                }
            }
        }
    }
}

@Composable
private fun TrackLazyList(songs: List<SongModel>, onPlay: (Int) -> Unit) {
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        itemsIndexed(songs) { idx, song ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(64.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(Color.White.copy(alpha = 0.06f))
                    .clickable { onPlay(idx) }
                    .padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(song.title, color = Color.White, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(song.artistText, color = Color.White.copy(alpha = 0.62f), fontSize = 12.sp, maxLines = 1)
                }
                Text(MusicFormatters.formatDuration(song.durationMs), color = Color.White.copy(alpha = 0.45f), fontSize = 12.sp)
            }
        }
    }
}
