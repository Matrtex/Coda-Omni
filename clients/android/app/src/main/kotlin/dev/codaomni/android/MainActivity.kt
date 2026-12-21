// Android 原生客户端主 Activity 外壳：装配播放协调器、顶部操作栏、四大页面切换、悬浮播放岛与液态胶囊底栏。

package dev.codaomni.android

import android.Manifest
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.playback.rememberPlaybackCoordinator
import dev.codaomni.android.ui.components.FloatingMiniPlayer
import dev.codaomni.android.ui.components.LiquidDockItem
import dev.codaomni.android.ui.components.LiquidGlassFloatingDock
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.android.ui.screens.HomeScreen
import dev.codaomni.android.ui.screens.LibraryScreen
import dev.codaomni.android.ui.screens.PlatformsScreen
import dev.codaomni.android.ui.screens.SearchScreen
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.PluginSummaryModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            Surface(modifier = Modifier.fillMaxSize(), color = Color(0xFF111216)) {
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
    val playback = rememberPlaybackCoordinator(context, bridge)

    var activeTab by remember { mutableStateOf("home") }
    var nowPlayingOpen by remember { mutableStateOf(false) }
    var bridgeOnline by remember { mutableStateOf(false) }
    var bridgeUrlInput by remember { mutableStateOf(bridge.baseUrl) }
    var syncStatus by remember { mutableStateOf("") }
    var searchKeyword by remember { mutableStateOf("") }

    val localTracks = remember { mutableStateListOf<SongModel>() }
    val recommendTracks = remember { mutableStateListOf<SongModel>() }
    val likedTracks = remember { mutableStateListOf<SongModel>() }
    val searchResults = remember { mutableStateListOf<SongModel>() }
    val plugins = remember { mutableStateListOf<PluginSummaryModel>() }

    suspend fun refreshBridgeData() {
        bridgeOnline = bridge.checkHealth()
        plugins.clear()
        recommendTracks.clear()
        if (bridgeOnline) {
            plugins.addAll(bridge.listPlugins())
            recommendTracks.addAll(bridge.fetchRecommend())
        }
    }

    val notificationPermLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !OemMediaCompat.hasNotificationPermission(context)) {
            notificationPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        refreshBridgeData()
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

    if (nowPlayingOpen && playback.currentSong != null) {
        val song = playback.currentSong!!
        val cursor = LyricParser.findCursor(playback.lyrics, playback.positionMs, playback.lyricOffsetMs)
        NowPlayingScreen(
            song = song,
            artwork = playback.currentArtwork,
            fluidColors = playback.fluidColors,
            isPlaying = playback.isPlaying,
            isLiked = likedTracks.any { it.songKey == song.songKey },
            loopMode = playback.loopMode,
            positionMs = playback.positionMs,
            durationMs = playback.durationMs,
            qualityLabel = playback.qualityLabel,
            lyrics = playback.lyrics,
            cursor = cursor,
            lyricOffsetMs = playback.lyricOffsetMs,
            queue = playback.allQueueTracks,
            currentQueueIndex = playback.currentQueueIndex,
            comments = playback.comments,
            sleepMinutesLeft = playback.sleepMinutesLeft,
            onDismiss = { nowPlayingOpen = false },
            onTogglePlay = { playback.togglePlayPause() },
            onToggleLike = {
                val idx = likedTracks.indexOfFirst { it.songKey == song.songKey }
                if (idx >= 0) likedTracks.removeAt(idx) else likedTracks.add(0, song)
            },
            onCycleLoopMode = { playback.cycleLoopMode() },
            onCycleSleepTimer = { playback.cycleSleepTimer() },
            onAdjustLyricOffset = { playback.adjustLyricOffset(it) },
            onSelectQueueIndex = { playback.selectQueueIndex(it) },
            onPrev = { playback.playPrevious() },
            onNext = { playback.playNext(manual = true) },
            onSeek = { playback.seekTo(it) },
        )
        return
    }

    val navTabs = remember {
        listOf(
            LiquidDockItem("home", "主页", Icons.Rounded.Home),
            LiquidDockItem("library", "音乐库", Icons.Rounded.LibraryMusic),
            LiquidDockItem("plugins", "扩展", Icons.Rounded.Extension),
        )
    }

    Box(modifier = Modifier.fillMaxSize().background(Color(0xFF111216))) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(
                    start = 20.dp,
                    end = 20.dp,
                    top = 22.dp,
                    bottom = if (playback.currentSong != null) 148.dp else 88.dp,
                ),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = when (activeTab) {
                        "search" -> "搜索"
                        "library" -> "音乐库"
                        "plugins" -> "插件与同步"
                        else -> "主页"
                    },
                    color = Color.White,
                    fontSize = 30.sp,
                    fontWeight = FontWeight.Bold,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    LiquidGlassOrbButton(size = 38.dp, onClick = { audioPicker.launch(arrayOf("audio/*")) }) {
                        Icon(Icons.Rounded.FolderOpen, contentDescription = "导入音频", tint = Color.White, modifier = Modifier.size(18.dp))
                    }
                    LiquidGlassOrbButton(size = 38.dp, onClick = { scope.launch { refreshBridgeData() } }) {
                        Icon(Icons.Rounded.Refresh, contentDescription = "刷新", tint = if (bridgeOnline) Color(0xFF4ADE80) else Color.White, modifier = Modifier.size(18.dp))
                    }
                }
            }

            Spacer(modifier = Modifier.height(18.dp))

            when (activeTab) {
                "search" -> SearchScreen(
                    keyword = searchKeyword,
                    onKeywordChange = { searchKeyword = it },
                    results = searchResults,
                    activeSongKey = playback.currentSong?.songKey,
                    onSearch = {
                        scope.launch {
                            searchResults.clear()
                            val kw = searchKeyword.trim()
                            if (kw.isNotEmpty()) {
                                searchResults.addAll(localTracks.filter { it.title.contains(kw, ignoreCase = true) || it.artistText.contains(kw, ignoreCase = true) })
                                if (bridgeOnline) searchResults.addAll(bridge.aggregateSearchSongs(kw))
                            }
                        }
                    },
                    onPlayIndex = { idx -> playback.playSongList(searchResults, idx) },
                )

                "library" -> LibraryScreen(
                    records = playback.records,
                    likedTracks = likedTracks,
                    activeSongKey = playback.currentSong?.songKey,
                    onPlayLikedIndex = { idx -> playback.playSongList(likedTracks, idx) },
                )

                "plugins" -> PlatformsScreen(
                    bridge = bridge,
                    bridgeUrlInput = bridgeUrlInput,
                    onBridgeUrlChange = { bridgeUrlInput = it },
                    onConnectBridge = {
                        bridge.baseUrl = bridgeUrlInput
                        scope.launch { refreshBridgeData() }
                    },
                    plugins = plugins,
                    likedCount = likedTracks.size,
                    syncStatus = syncStatus,
                    onStatusMessage = { msg -> syncStatus = msg },
                    onImportLikedSongs = { incoming ->
                        val existing = likedTracks.map { it.songKey }.toSet()
                        likedTracks.addAll(0, incoming.filter { it.songKey !in existing })
                    },
                    onRefreshAll = { scope.launch { refreshBridgeData() } },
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

                else -> HomeScreen(
                    localTracks = localTracks,
                    recommendTracks = recommendTracks,
                    activeSongKey = playback.currentSong?.songKey,
                    onPlayTracks = { list, idx -> playback.playSongList(list, idx) },
                    onOpenPlatforms = { activeTab = "plugins" },
                    onImportLocalAudio = { audioPicker.launch(arrayOf("audio/*")) },
                )
            }
        }

        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            playback.currentSong?.let { song ->
                FloatingMiniPlayer(
                    song = song,
                    artwork = playback.currentArtwork,
                    isPlaying = playback.isPlaying,
                    onOpenNowPlaying = { nowPlayingOpen = true },
                    onTogglePlay = { playback.togglePlayPause() },
                    onNext = { playback.playNext(manual = true) },
                )
            }

            LiquidGlassFloatingDock(
                items = navTabs,
                activeTab = activeTab,
                onSelectTab = { activeTab = it },
            )
        }
    }
}
