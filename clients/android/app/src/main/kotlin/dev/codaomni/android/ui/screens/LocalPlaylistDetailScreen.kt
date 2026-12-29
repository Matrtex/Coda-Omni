// 自建歌单全屏详情页：复用在线歌单主色氛围画布、居中连续曲率大封面、唯一播放主钮与内联曲目整理。
package dev.codaomni.android.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.LibraryActions
import dev.codaomni.android.LocalPane
import dev.codaomni.android.PlaylistCoverCodec
import dev.codaomni.android.PlaylistEditorHost
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.moved
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

/** 为唯一主按钮「播放全部」计算高对比度珊瑚红（红底封面自动回退至对比度安全主色）。 */
internal fun resolveLocalPlaylistPrimaryColors(
    spec: LiquidGlassSpec,
    tone: ArtistTonePalette,
): Pair<Color, Color> {
    val coral = spec.platformAccent
    return if (computeContrastRatio(coral, tone.canvasTop) >= 3.0f) {
        coral to Color.White
    } else {
        tone.primaryButtonBg to tone.primaryButtonFg
    }
}

/** 挂载在主页面背景层内的自建歌单全屏详情宿主，支持与在线详情页一致的底栏折射与返回栈协作。 */
@Composable
internal fun LocalPlaylistDetailHost(
    actions: LibraryActions,
    host: PlaylistEditorHost,
    isLight: Boolean,
    frame: Modifier,
) {
    val store = actions.store
    val playlist = store.lists.firstOrNull { it.id == store.selected } ?: return
    val playback = actions.nav.playback
    CompositionLocalProvider(LocalDetailFrame provides frame) {
        LocalPlaylistDetailScreen(
            playlist = playlist,
            activeSongKey = playback.currentSong?.songKey,
            isPlaying = playback.isPlaying,
            isLight = isLight,
            exportRetryPending = host.exportRetryPending,
            onBack = store::closePlaylist,
            onPlayTrack = { idx -> host.play(playlist, idx) },
            onAddAllToQueue = {
                if (playlist.songs.isNotEmpty()) {
                    playback.appendPage(playlist.songs)
                    store.notify("已将 ${playlist.songs.size} 首加入播放队列")
                }
            },
            onEnqueueNext = playback::enqueueNext,
            onPickCover = { host.pickCoverForPlaylist(playlist.id) },
            onResetCover = { host.clearCoverForPlaylist(playlist.id) },
            onEditMetadata = { host.openEditDialog(playlist) },
            onExportPlaylist = { host.exportSingle(playlist) },
            onRetryExport = host::retryExport,
            onDiscardExport = host::discardExport,
            onMoveTrack = { from, to ->
                host.update(playlist) { it.update(it.songs.moved(from, to)) }
            },
            onRemoveTrack = { song ->
                host.update(playlist) { list -> list.update(list.songs.filterNot { it.songKey == song.songKey }) }
            },
            onDeletePlaylist = { host.requestDelete(playlist) },
        )
    }
}

@Composable
internal fun LocalPlaylistDetailScreen(
    playlist: LocalPlaylist,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    exportRetryPending: Boolean,
    onBack: () -> Unit,
    onPlayTrack: (Int) -> Unit,
    onAddAllToQueue: () -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onPickCover: () -> Unit,
    onResetCover: () -> Unit,
    onEditMetadata: () -> Unit,
    onExportPlaylist: () -> Unit,
    onRetryExport: () -> Unit,
    onDiscardExport: () -> Unit,
    onMoveTrack: (Int, Int) -> Unit,
    onRemoveTrack: (SongModel) -> Unit,
    onDeletePlaylist: () -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val customBmp = playlist.coverImage?.let { cover ->
        key(cover) {
            produceState<ImageBitmap?>(null, cover) {
                value = withContext(Dispatchers.Default) { PlaylistCoverCodec.decodeForDisplay(cover) }
            }.value
        }
    }
    val fallbackSong = remember(playlist.songs) { playlist.songs.firstOrNull { !it.coverUrl.isNullOrBlank() } }
    val fallbackBmp = rememberCachedArtwork(
        fallbackSong?.coverUrl,
        fallbackSong?.songKey ?: playlist.id,
        targetDp = 360,
        referer = fallbackSong?.coverReferer,
    )
    val coverBmp = customBmp ?: fallbackBmp
    val tone = rememberDetailTonePalette(coverBmp, isLight)
    val canvasLight = tone.contrast.isBrightBackdrop
    val setImmersiveHero = LocalImmersiveHeroSetter.current
    DisposableEffect(setImmersiveHero, canvasLight) {
        setImmersiveHero?.invoke(if (canvasLight) ArtistHeader.CanvasLight else ArtistHeader.CanvasDark)
        onDispose { setImmersiveHero?.invoke(ArtistHeader.Hidden) }
    }

    var editingTracks by rememberSaveable(playlist.id) { mutableStateOf(false) }
    LaunchedEffect(playlist.songs.isEmpty()) {
        if (playlist.songs.isEmpty() && editingTracks) editingTracks = false
    }
    BackHandler { if (editingTracks) editingTracks = false else onBack() }

    val listState = rememberPersistentLazyListState("local-playlist:${playlist.id}")
    SyncLiquidGlassScroll(listState)
    val pane = LocalPane.current
    val frame = LocalDetailFrame.current
    val bottomInset = rememberPageBottomInset()

    val heroContent: @Composable (Boolean) -> Unit = { splitPane ->
        LocalPlaylistHero(
            playlist = playlist,
            coverBmp = coverBmp,
            tone = tone,
            spec = spec,
            editingTracks = editingTracks,
            splitPane = splitPane,
            onBack = { if (editingTracks) editingTracks = false else onBack() },
            onPlayAll = { if (playlist.songs.isNotEmpty()) onPlayTrack(0) },
            onPickCover = onPickCover,
            onResetCover = onResetCover,
            onEditMetadata = onEditMetadata,
            onToggleEditTracks = { editingTracks = !editingTracks },
            onExportPlaylist = onExportPlaylist,
            onAddAllToQueue = onAddAllToQueue,
            onDeletePlaylist = onDeletePlaylist,
        )
    }

    val trackListItems: LazyListScope.() -> Unit = {
        if (exportRetryPending) {
            item(key = "local-pl-export-retry") {
                ExportRetryStrip(tone, onRetryExport, onDiscardExport)
            }
        }
        if (playlist.songs.isEmpty()) {
            item(key = "local-pl-empty") {
                Text(
                    text = "还没有歌曲，点曲目旁的 ••• 或播放页操作菜单即可添加歌曲。",
                    color = tone.contrast.inkSecondary,
                    fontSize = 13.5.sp,
                    lineHeight = 20.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 28.dp),
                )
            }
        } else {
            item(key = "local-pl-header") {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            text = if (editingTracks) "整理曲目" else "歌单曲目",
                            color = tone.contrast.inkPrimary,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "共 ${playlist.songs.size} 首",
                            color = tone.contrast.inkSecondary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                            .iosTactileClickable(role = Role.Button) { editingTracks = !editingTracks }
                            .padding(horizontal = 4.dp),
                        contentAlignment = Alignment.CenterEnd,
                    ) {
                        Text(
                            text = if (editingTracks) "完成" else "整理",
                            color = tone.contrast.inkPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
            if (!editingTracks) {
                itemsIndexed(playlist.songs, key = { idx, song -> "lpl-${song.songKey}-$idx" }) { idx, song ->
                    Box(modifier = Modifier.padding(horizontal = 18.dp)) {
                        TrackItemRow(
                            song = song,
                            isActive = activeSongKey == song.songKey,
                            isPlaying = isPlaying,
                            isLight = canvasLight,
                            onPlay = { onPlayTrack(idx) },
                            onEnqueueNext = { onEnqueueNext(song) },
                            showDivider = idx + 1 < playlist.songs.size,
                            contrastOverride = tone.contrast,
                        )
                    }
                }
            } else {
                itemsIndexed(playlist.songs, key = { _, song -> "lpl-edit-${song.songKey}" }) { idx, song ->
                    LocalPlaylistEditableTrackRow(
                        song = song,
                        index = idx,
                        tone = tone,
                        spec = spec,
                        onPlay = { onPlayTrack(idx) },
                        onMove = { to -> onMoveTrack(idx, to) },
                        onRemove = { onRemoveTrack(song) },
                    )
                }
                item(key = "local-pl-edit-hint") {
                    Text(
                        text = "长按右侧手柄拖动排序。自选封面仅保存在本机。",
                        color = tone.contrast.inkSecondary,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(horizontal = 22.dp, vertical = 6.dp),
                    )
                }
            }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
            .background(Brush.verticalGradient(0f to tone.canvasTop, 0.56f to tone.canvasTop, 1f to tone.canvasBottom)),
    ) {
        if (!pane.splitDetail) {
            LazyColumn(
                state = listState,
                modifier = frame.fillMaxSize().wrapContentWidth(Alignment.CenterHorizontally)
                    .widthIn(max = pane.readableWidth).fillMaxWidth(),
                contentPadding = PaddingValues(bottom = bottomInset),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                item(key = "local-pl-hero") { heroContent(false) }
                trackListItems()
            }
        } else {
            Row(
                frame.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                    .padding(bottom = bottomInset),
            ) {
                Box(Modifier.weight(0.44f).fillMaxHeight()) { heroContent(true) }
                LazyColumn(
                    state = listState,
                    modifier = Modifier.weight(0.56f).fillMaxHeight(),
                    contentPadding = PaddingValues(top = 12.dp, bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) { trackListItems() }
            }
        }
    }
}

@Composable
private fun LocalPlaylistHero(
    playlist: LocalPlaylist,
    coverBmp: ImageBitmap?,
    tone: ArtistTonePalette,
    spec: LiquidGlassSpec,
    editingTracks: Boolean,
    splitPane: Boolean,
    onBack: () -> Unit,
    onPlayAll: () -> Unit,
    onPickCover: () -> Unit,
    onResetCover: () -> Unit,
    onEditMetadata: () -> Unit,
    onToggleEditTracks: () -> Unit,
    onExportPlaylist: () -> Unit,
    onAddAllToQueue: () -> Unit,
    onDeletePlaylist: () -> Unit,
) {
    val canvasLight = tone.contrast.isBrightBackdrop
    val topInk = tone.contrast.inkPrimary
    val (playBg, playFg) = resolveLocalPlaylistPrimaryColors(spec, tone)
    val canPlay = playlist.songs.isNotEmpty()
    var menuOpen by remember { mutableStateOf(false) }
    val glowColor = if (canvasLight) Color.White.copy(alpha = 0.24f) else Color.White.copy(alpha = 0.08f)

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (splitPane) Modifier.fillMaxHeight() else Modifier)
            .drawBehind {
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(glowColor, Color.Transparent),
                        center = Offset(size.width * 0.5f, size.height * 0.42f),
                        radius = size.width * 0.62f,
                    ),
                )
            },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .then(if (splitPane) Modifier.verticalScroll(rememberScrollState()) else Modifier.statusBarsPadding())
                .padding(horizontal = 20.dp)
                .padding(top = 12.dp, bottom = 14.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                LiquidGlassOrbButton(size = 38.dp, onClick = onBack, isLight = canvasLight) {
                    CodaSfIcon(CodaSfGlyph.ChevronLeft, topInk, 15.dp, contentDescription = "返回")
                }
                Box {
                    if (editingTracks) {
                        Box(
                            modifier = Modifier
                                .height(38.dp)
                                .iosLiquidGlass(99.dp, tintAlpha = if (canvasLight) 0.72f else 0.52f, elevation = 8.dp, isLight = canvasLight)
                                .iosTactileClickable(role = Role.Button, onClick = onToggleEditTracks)
                                .padding(horizontal = 16.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text("完成", color = topInk, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                        }
                    } else {
                        LiquidGlassOrbButton(size = 38.dp, onClick = { menuOpen = true }, isLight = canvasLight) {
                            CodaSfIcon(CodaSfGlyph.More, topInk, 16.dp, contentDescription = "歌单更多操作")
                        }
                        DropdownMenu(
                            expanded = menuOpen,
                            onDismissRequest = { menuOpen = false },
                            shape = IosSquircleShape(16.dp),
                            containerColor = spec.groupPaper,
                        ) {
                            DropdownMenuItem(
                                text = { Text("编辑名称与封面", color = spec.foregroundInk, fontSize = 14.sp) },
                                onClick = { menuOpen = false; onEditMetadata() },
                            )
                            DropdownMenuItem(
                                text = { Text(if (playlist.coverImage != null) "更换封面" else "自选封面", color = spec.foregroundInk, fontSize = 14.sp) },
                                onClick = { menuOpen = false; onPickCover() },
                            )
                            if (playlist.coverImage != null) {
                                DropdownMenuItem(
                                    text = { Text("恢复默认封面", color = spec.foregroundInk, fontSize = 14.sp) },
                                    onClick = { menuOpen = false; onResetCover() },
                                )
                            }
                            if (canPlay) {
                                DropdownMenuItem(
                                    text = { Text("整理曲目顺序", color = spec.foregroundInk, fontSize = 14.sp) },
                                    onClick = { menuOpen = false; onToggleEditTracks() },
                                )
                                DropdownMenuItem(
                                    text = { Text("加入播放队列", color = spec.foregroundInk, fontSize = 14.sp) },
                                    onClick = { menuOpen = false; onAddAllToQueue() },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text("导出歌单 JSON", color = spec.foregroundInk, fontSize = 14.sp) },
                                onClick = { menuOpen = false; onExportPlaylist() },
                            )
                            DropdownMenuItem(
                                text = { Text("删除歌单", color = spec.platformAccent, fontSize = 14.sp) },
                                onClick = { menuOpen = false; onDeletePlaylist() },
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.height(if (splitPane) 14.dp else 18.dp))

            val pane = LocalPane.current
            val coverSize = if (splitPane) (if (pane.height < 420.dp) 120.dp else 172.dp) else LocalPlaylistLayoutTokens.DetailCoverSize
            val coverRadius = if (splitPane) (if (pane.height < 420.dp) 18.dp else 22.dp) else LocalPlaylistLayoutTokens.DetailCoverRadius
            PlaylistEditableCover(
                customCover = playlist.coverImage,
                coverBitmap = coverBmp,
                size = coverSize,
                cornerRadius = coverRadius,
                isEditingCover = editingTracks,
                spec = LiquidGlassSpec.of(canvasLight),
                onPickCover = onPickCover,
                onResetCover = onResetCover,
                showMenuWhenHasCover = true,
            )

            Spacer(Modifier.height(18.dp))

            Text(
                text = playlist.title,
                color = tone.contrast.inkPrimary,
                fontSize = if (splitPane) 22.sp else 26.sp,
                lineHeight = if (splitPane) 28.sp else 32.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
            )

            Spacer(Modifier.height(5.dp))

            val meta = if (playlist.songs.isEmpty()) "自建歌单 · 暂无曲目" else "自建歌单 · ${playlist.songs.size} 首曲目"
            Text(
                text = meta,
                color = tone.contrast.inkSecondary,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )

            Spacer(Modifier.height(18.dp))

            Row(
                modifier = Modifier
                    .widthIn(min = 196.dp, max = 260.dp)
                    .height(48.dp)
                    .iosTactileClickable(enabled = canPlay, pressedScale = 0.96f, role = Role.Button, onClick = onPlayAll)
                    .clip(IosSquircleShape(LocalPlaylistLayoutTokens.PrimaryPlayRadius))
                    .background(playBg.copy(alpha = if (canPlay) 1f else 0.45f))
                    .padding(horizontal = 28.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                CodaSfIcon(CodaSfGlyph.Play, playFg, 16.dp)
                Text("播放全部", color = playFg, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
            }
        }
    }
}

@Composable
private fun ExportRetryStrip(tone: ArtistTonePalette, onRetry: () -> Unit, onDiscard: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 18.dp)
            .clip(IosSquircleShape(IndexRadii.MediumCard))
            .background(tone.contrast.surface)
            .padding(horizontal = 14.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("上次导出未完成", color = tone.contrast.inkPrimary, fontSize = 13.sp, modifier = Modifier.weight(1f))
        Box(
            Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp).iosTactileClickable(role = Role.Button, onClick = onRetry),
            contentAlignment = Alignment.Center,
        ) { Text("重试导出", color = tone.contrast.inkPrimary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold) }
        Box(
            Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp).iosTactileClickable(role = Role.Button, onClick = onDiscard),
            contentAlignment = Alignment.Center,
        ) { Text("放弃", color = tone.contrast.inkSecondary, fontSize = 13.sp) }
    }
}

@Composable
private fun LocalPlaylistEditableTrackRow(
    song: SongModel,
    index: Int,
    tone: ArtistTonePalette,
    spec: LiquidGlassSpec,
    onPlay: () -> Unit,
    onMove: (Int) -> Unit,
    onRemove: () -> Unit,
) {
    var delta by remember { mutableFloatStateOf(0f) }
    val onMoveLatest by rememberUpdatedState(onMove)
    val rowHeight = maxOf(64.dp, with(LocalDensity.current) { 46.sp.toDp() + 16.dp })
    val thumb = rememberCachedArtwork(song.coverUrl, song.songKey, referer = song.coverReferer)
    val cardRadius = IndexRadii.MediumCard
    val thumbRadius = concentricRadius(cardRadius, 12.dp)
    val cardShape = IosSquircleShape(cardRadius)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 18.dp)
            .height(rowHeight)
            .clip(cardShape)
            .background(tone.contrast.surface)
            .border(0.5.dp, tone.contrast.border, cardShape)
            .padding(start = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier.weight(1f).fillMaxHeight().iosTactileClickable(pressedScale = 0.985f, onClick = onPlay),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier.size(40.dp).clip(IosSquircleShape(thumbRadius))
                    .background(tone.contrast.border.copy(alpha = 0.5f)),
                contentAlignment = Alignment.Center,
            ) {
                if (thumb != null) Image(thumb, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                else CodaSfIcon(CodaSfGlyph.MusicNote, tone.contrast.inkMuted, 18.dp)
            }
            Column {
                Text(song.title, color = tone.contrast.inkPrimary, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("${song.artistText} · ${song.sourceId}", color = tone.contrast.inkSecondary, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Box(
            modifier = Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                .iosTactileClickable(role = Role.Button, onClick = onRemove).padding(horizontal = 6.dp),
            contentAlignment = Alignment.Center,
        ) {
            val dangerInk = if (computeContrastRatio(spec.platformAccent, tone.canvasTop) >= 3.0f) {
                spec.platformAccent
            } else tone.contrast.inkPrimary
            Text("移除", color = dangerInk, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        }
        Box(
            modifier = Modifier.size(48.dp).offset { IntOffset(0, delta.roundToInt()) }
                .pointerInput(index, rowHeight) {
                    detectDragGesturesAfterLongPress(
                        onDragStart = { delta = 0f },
                        onDragCancel = { delta = 0f },
                        onDragEnd = {
                            val to = index + (delta / rowHeight.toPx()).roundToInt()
                            if (to != index) onMoveLatest(to)
                            delta = 0f
                        },
                    ) { change, amount -> change.consume(); delta += amount.y }
                },
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(CodaSfGlyph.DragHandle, tone.contrast.inkSecondary, 19.dp, "长按拖动排序")
        }
    }
}
