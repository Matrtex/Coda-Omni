// Android 原生客户端主 Activity（Compose 导航、Media3 自动连播、封面流光提取、监听报告与插件中心）。

package dev.codaomni.android

import android.content.ComponentName
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.MoreExecutors
import dev.codaomni.android.ui.ArtworkCache
import dev.codaomni.android.ui.FluidColors
import dev.codaomni.android.ui.NowPlayingScreen
import dev.codaomni.android.ui.PluginsAndSyncTab
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.MusicFormatters
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.QueueController
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.Job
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
    var bridgeUrlInput by remember { mutableStateOf(bridge.baseUrl) }
    var syncStatus by remember { mutableStateOf("") }
    var currentSong by remember { mutableStateOf<SongModel?>(null) }
    var currentQueueIndex by remember { mutableIntStateOf(-1) }
    var currentArtwork by remember { mutableStateOf<ImageBitmap?>(null) }
    var fluidColors by remember { mutableStateOf(FluidColors.seeded("Coda-Omni")) }
    var isPlaying by remember { mutableStateOf(false) }
    var positionMs by remember { mutableLongStateOf(0L) }
    var durationMs by remember { mutableLongStateOf(0L) }
    var qualityLabel by remember { mutableStateOf("标准") }
    var searchKeyword by remember { mutableStateOf("") }
    var lyrics by remember { mutableStateOf<List<LyricLineModel>>(emptyList()) }
    var comments by remember { mutableStateOf<List<CommentItemModel>>(emptyList()) }
    var lyricOffsetMs by remember { mutableLongStateOf(0L) }
    var loopMode by remember { mutableStateOf(LoopMode.REPEAT_ALL) }
    var sleepMinutesLeft by remember { mutableIntStateOf(0) }
    var sleepJob by remember { mutableStateOf<Job?>(null) }
    var sessionStartedMs by remember { mutableLongStateOf(0L) }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val recommendTracks = remember { mutableStateListOf<SongModel>() }
    val likedTracks = remember { mutableStateListOf<SongModel>() }
    val searchResults = remember { mutableStateListOf<SongModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }
    val records = remember { mutableStateListOf<ListeningRecordModel>() }

    suspend fun refreshBridgeData() {
        bridgeOnline = bridge.checkHealth()
        plugins.clear()
        recommendTracks.clear()
        if (bridgeOnline) {
            plugins.addAll(bridge.listPlugins())
            recommendTracks.addAll(bridge.fetchRecommend())
        }
    }

    fun flushListeningRecord() {
        val song = currentSong ?: return
        if (sessionStartedMs <= 0L) return
        val elapsed = System.currentTimeMillis() - sessionStartedMs
        sessionStartedMs = 0L
        if (elapsed >= 3000L) {
            records.add(0, ListeningRecordModel(song = song, playedAtMs = System.currentTimeMillis(), listenedMs = elapsed))
        }
    }

    fun playSongList(songs: List<SongModel>, startIndex: Int) {
        if (songs.isEmpty()) return
        flushListeningRecord()
        queue.setQueue(songs, startIndex)
        val song = queue.currentSong ?: return
        currentSong = song
        currentQueueIndex = queue.allTracks.indexOf(song)
        positionMs = 0L
        durationMs = song.durationMs
        lyrics = emptyList()
        comments = emptyList()
        sessionStartedMs = System.currentTimeMillis()

        scope.launch {
            val (bmp, colors) = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey)
            if (currentSong?.songKey == song.songKey) {
                currentArtwork = bmp
                fluidColors = colors
            }
        }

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
                .setMediaMetadata(MediaMetadata.Builder().setTitle(song.title).setArtist(song.artistText).build())
                .build()
            mediaController?.apply {
                setMediaItem(item)
                prepare()
                play()
            }
            val (lrc, trans, roman) = bridge.resolveLyrics(song)
            lyrics = if (!lrc.isNullOrBlank()) LyricParser.parseLrc(lrc, trans, roman) else emptyList()
            comments = bridge.fetchComments(song)
        }
    }

    // 挂载 Media3 Player.Listener 自动连播下一首，彻底闭环后台连续播放
    DisposableEffect(mediaController) {
        val ctrl = mediaController
        val listener = object : Player.Listener {
            override fun onPlaybackStateChanged(state: Int) {
                if (state == Player.STATE_ENDED) {
                    val nextSong = queue.moveNext(manual = false)
                    if (nextSong != null) {
                        playSongList(queue.allTracks, queue.allTracks.indexOf(nextSong))
                    } else {
                        isPlaying = false
                    }
                }
            }
        }
        ctrl?.addListener(listener)
        onDispose { ctrl?.removeListener(listener) }
    }

    LaunchedEffect(Unit) {
        val token = SessionToken(context, ComponentName(context, CodaPlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({ mediaController = future.get() }, MoreExecutors.directExecutor())
        refreshBridgeData()
    }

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
                ),
            )
        }
    }

    if (nowPlayingOpen && currentSong != null) {
        val song = currentSong!!
        val cursor = LyricParser.findCursor(lyrics, positionMs, lyricOffsetMs)
        NowPlayingScreen(
            song = song,
            artwork = currentArtwork,
            fluidColors = fluidColors,
            isPlaying = isPlaying,
            isLiked = likedTracks.any { it.songKey == song.songKey },
            loopMode = loopMode,
            positionMs = positionMs,
            durationMs = durationMs,
            qualityLabel = qualityLabel,
            lyrics = lyrics,
            cursor = cursor,
            lyricOffsetMs = lyricOffsetMs,
            queue = queue.allTracks,
            currentQueueIndex = currentQueueIndex,
            comments = comments,
            sleepMinutesLeft = sleepMinutesLeft,
            onDismiss = { nowPlayingOpen = false },
            onTogglePlay = { mediaController?.let { if (it.isPlaying) it.pause() else it.play() } },
            onToggleLike = {
                val idx = likedTracks.indexOfFirst { it.songKey == song.songKey }
                if (idx >= 0) likedTracks.removeAt(idx) else likedTracks.add(0, song)
            },
            onCycleLoopMode = {
                val all = LoopMode.entries
                val nextMode = all[(all.indexOf(loopMode) + 1) % all.size]
                loopMode = nextMode
                queue.loopMode = nextMode
            },
            onCycleSleepTimer = {
                val presets = listOf(0, 15, 30, 60)
                val next = presets[(presets.indexOf(sleepMinutesLeft) + 1) % presets.size]
                sleepJob?.cancel()
                sleepMinutesLeft = next
                if (next > 0) {
                    sleepJob = scope.launch {
                        while (sleepMinutesLeft > 0) {
                            delay(60_000L)
                            sleepMinutesLeft -= 1
                        }
                        mediaController?.pause()
                    }
                }
            },
            onAdjustLyricOffset = { delta -> lyricOffsetMs += delta },
            onSelectQueueIndex = { idx -> playSongList(queue.allTracks, idx) },
            onPrev = { queue.movePrevious()?.let { playSongList(queue.allTracks, queue.allTracks.indexOf(it)) } },
            onNext = { queue.moveNext(true)?.let { playSongList(queue.allTracks, queue.allTracks.indexOf(it)) } },
            onSeek = { mediaController?.seekTo(it) },
        )
        return
    }

    Scaffold(
        containerColor = Color(0xFF0C0D12),
        bottomBar = {
            Column {
                currentSong?.let { song ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 6.dp)
                            .height(64.dp)
                            .clip(RoundedCornerShape(20.dp))
                            .background(fluidColors.primary.copy(alpha = 0.85f))
                            .clickable { nowPlayingOpen = true }
                            .padding(horizontal = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Box(
                            modifier = Modifier.size(42.dp).clip(RoundedCornerShape(10.dp)).background(Color.White.copy(alpha = 0.14f)),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (currentArtwork != null) {
                                Image(bitmap = currentArtwork!!, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                            } else {
                                Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White)
                            }
                        }
                        Spacer(modifier = Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(song.title, color = Color.White, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("${song.artistText} · $qualityLabel", color = Color.White.copy(alpha = 0.72f), fontSize = 12.sp, maxLines = 1)
                        }
                        Button(
                            onClick = { mediaController?.let { if (it.isPlaying) it.pause() else it.play() } },
                            colors = ButtonDefaults.buttonColors(containerColor = fluidColors.accent),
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
        Column(modifier = Modifier.fillMaxSize().padding(padding).padding(horizontal = 20.dp, vertical = 16.dp)) {
            Text(
                text = when (activeTab) {
                    "search" -> "聚合搜索"
                    "library" -> "音乐库与听歌报告"
                    "plugins" -> "插件中心与同步"
                    else -> "Coda-Omni"
                },
                color = Color.White,
                fontSize = 26.sp,
                fontWeight = FontWeight.Bold,
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = if (bridgeOnline) "纯原生 Android · 桥接在线（${plugins.size} 插件）" else "纯原生 Android 离线模式 · 不内置第三方平台插件",
                color = Color.White.copy(alpha = 0.65f),
                fontSize = 12.5.sp,
            )
            Spacer(modifier = Modifier.height(14.dp))

            when (activeTab) {
                "search" -> {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedTextField(value = searchKeyword, onValueChange = { searchKeyword = it }, placeholder = { Text("搜索歌曲或歌手...") }, modifier = Modifier.weight(1f), singleLine = true)
                        Button(
                            onClick = {
                                scope.launch {
                                    searchResults.clear()
                                    val kw = searchKeyword.trim()
                                    if (kw.isNotEmpty()) {
                                        searchResults.addAll(localTracks.filter { it.title.contains(kw, ignoreCase = true) || it.artistText.contains(kw, ignoreCase = true) })
                                        if (bridgeOnline) searchResults.addAll(bridge.aggregateSearchSongs(kw))
                                    }
                                }
                            },
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44)),
                        ) { Text("搜索") }
                    }
                    Spacer(modifier = Modifier.height(12.dp))
                    TrackLazyList(searchResults) { idx -> playSongList(searchResults, idx) }
                }

                "library" -> {
                    val report = remember(records.size) { ListeningReportModel.build(records) }
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ReportStatCard("播放次", "${report.totalPlays}", Modifier.weight(1f))
                        ReportStatCard("分钟", "${report.totalMinutes}", Modifier.weight(1f))
                        ReportStatCard("常听", report.topArtist, Modifier.weight(1f))
                    }
                    Spacer(modifier = Modifier.height(14.dp))
                    Text("我喜欢的音乐 (${likedTracks.size})", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                    Spacer(modifier = Modifier.height(8.dp))
                    TrackLazyList(likedTracks) { idx -> playSongList(likedTracks, idx) }
                }

                "plugins" -> {
                    PluginsAndSyncTab(
                        bridgeUrlInput = bridgeUrlInput,
                        onBridgeUrlChange = { bridgeUrlInput = it },
                        onConnectBridge = {
                            bridge.baseUrl = bridgeUrlInput
                            scope.launch { refreshBridgeData() }
                        },
                        plugins = plugins,
                        likedCount = likedTracks.size,
                        syncStatus = syncStatus,
                        onPushSync = {
                            scope.launch {
                                syncStatus = if (bridge.pushSyncSnapshot(likedTracks)) "已推送 ${likedTracks.size} 首喜爱曲目" else "推送失败"
                            }
                        },
                        onPullSync = {
                            scope.launch {
                                val pulled = bridge.pullSyncLikedSongs()
                                val existing = likedTracks.map { it.songKey }.toSet()
                                val added = pulled.filter { it.songKey !in existing }
                                likedTracks.addAll(0, added)
                                syncStatus = "已从云端合并 ${added.size} 首喜爱曲目"
                            }
                        },
                        onInstallPluginUrl = { url -> scope.launch { if (bridge.installPluginFromUrl(url)) refreshBridgeData() } },
                        onInstallLxScript = { code -> scope.launch { if (bridge.installLxScript(code)) syncStatus = "已安装洛雪自定义音源" } },
                        onTogglePluginMode = { p ->
                            val nextMode = if (p.mode == "enabled") "match-only" else "enabled"
                            scope.launch { if (bridge.setPluginMode(p.id, nextMode)) refreshBridgeData() }
                        },
                    )
                }

                else -> {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(onClick = { audioPicker.launch(arrayOf("audio/*")) }, colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFC3C44))) {
                            Text("导入本机离线音频")
                        }
                        Button(onClick = { scope.launch { refreshBridgeData() } }, colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF23283A))) {
                            Text("刷新推荐")
                        }
                    }
                    Spacer(modifier = Modifier.height(14.dp))
                    val merged = remember(localTracks.size, recommendTracks.size) { localTracks + recommendTracks }
                    TrackLazyList(merged) { idx -> playSongList(merged, idx) }
                }
            }
        }
    }
}

@Composable
private fun ReportStatCard(label: String, value: String, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.clip(RoundedCornerShape(16.dp)).background(Color.White.copy(alpha = 0.07f)).padding(vertical = 12.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(value, color = Color(0xFFFC3C44), fontSize = 18.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(label, color = Color.White.copy(alpha = 0.65f), fontSize = 11.5.sp)
    }
}

@Composable
private fun TrackLazyList(songs: List<SongModel>, onPlay: (Int) -> Unit) {
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        itemsIndexed(songs) { idx, song ->
            var thumb by remember(song.coverUrl) { mutableStateOf<ImageBitmap?>(null) }
            LaunchedEffect(song.coverUrl) {
                if (!song.coverUrl.isNullOrBlank()) {
                    thumb = ArtworkCache.loadBitmapAndPalette(song.coverUrl, song.songKey).first
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth().height(64.dp).clip(RoundedCornerShape(12.dp)).background(Color.White.copy(alpha = 0.06f)).clickable { onPlay(idx) }.padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier = Modifier.size(44.dp).clip(RoundedCornerShape(8.dp)).background(Color.White.copy(alpha = 0.1f)),
                    contentAlignment = Alignment.Center,
                ) {
                    if (thumb != null) {
                        Image(bitmap = thumb!!, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    } else {
                        Icon(Icons.Rounded.MusicNote, contentDescription = null, tint = Color.White.copy(alpha = 0.55f))
                    }
                }
                Spacer(modifier = Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(song.title, color = Color.White, fontSize = 14.5.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(song.artistText, color = Color.White.copy(alpha = 0.62f), fontSize = 12.sp, maxLines = 1)
                }
                Text(MusicFormatters.formatDuration(song.durationMs), color = Color.White.copy(alpha = 0.45f), fontSize = 12.sp)
            }
        }
    }
}
