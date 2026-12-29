// Android「我的」极简个人中心组件：轻盈账号身份行、三宫格音乐资产入口（我喜欢的/最近播放/本地音乐）、二级曲目页与歌单行。

package dev.codaomni.android.ui.components

import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.*

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

enum class ProfileSubpage {
    NONE,
    LIKED,
    RECENT,
    LOCAL,
    PLATFORM_MANAGER,
    SETTINGS,
}

/** 二级跳转屏统一顶栏：紧贴状态栏下方，圆形返回球 + 页面标题 + 可选右侧操作胶囊（杜绝与主壳「我的」双标题叠层）。 */
@Composable
fun ProfileSubpageHeader(
    title: String,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onBack: () -> Unit,
    trailingAction: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(top = 10.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        LiquidGlassOrbButton(size = 36.dp, isLight = isLight, onClick = onBack) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronLeft,
                tint = spec.foregroundInk,
                size = 15.dp,
                contentDescription = "返回",
            )
        }
        Text(
            text = title,
            color = spec.foregroundInk,
            fontSize = 20.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (title in listOf("设置与关于", "音乐平台与账号", "系统权限", "关于与更新")) {
            Box(Modifier.size(68.dp, 44.dp).clipToBounds().grooves(spec), contentAlignment = Alignment.Center) {
                IndexMark(spec)
            }
        }
        trailingAction?.invoke()
    }
}

/** 极简无冗余账号身份条：直接落于画布无笨重套娃大框，展示头像、昵称与已绑平台小标，轻点直达平台账号管理。 */
@Composable
fun ProfileIdentityStrip(
    loggedInAccount: PlatformAccountModel?,
    loggedInPlatforms: List<PlatformAccountModel>,
    headerAvatarBmp: ImageBitmap?,
    playlistCount: Int,
    installedPlatformCount: Int,
    spec: LiquidGlassSpec,
    onOpenPlatformManager: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(IosSquircleShape(16.dp))
            .iosTactileClickable(pressedScale = 0.985f, onClick = onOpenPlatformManager)
            .padding(vertical = 4.dp, horizontal = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(13.dp),
    ) {
        Box(
            modifier = Modifier
                .size(54.dp)
                .clip(CircleShape)
                .background(spec.surfaceCardBg)
                .then(
                    if (!spec.isLight) Modifier.border(0.8.dp, spec.surfaceBorder, CircleShape) else Modifier,
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (headerAvatarBmp != null) {
                Image(
                    bitmap = headerAvatarBmp,
                    contentDescription = loggedInAccount?.nickname ?: "账号",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else if (loggedInAccount != null) {
                Text(
                    text = loggedInAccount.nickname.take(1).uppercase().ifEmpty { "乐" },
                    color = spec.foregroundInk,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                )
            } else {
                CodaIcon(kind = CodaIconKind.Platforms, tint = spec.secondaryInk, size = 24.dp)
            }
        }

        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                text = loggedInAccount?.nickname?.ifBlank { "已登录听友" } ?: "点击登录账号",
                color = spec.foregroundInk,
                fontSize = 19.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (loggedInPlatforms.isNotEmpty()) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    loggedInPlatforms.take(4).forEach { pf ->
                        PlatformLogoIcon(
                            sourceId = pf.sourceId,
                            name = pf.shortName.ifBlank { pf.name },
                            size = 16.dp,
                            radius = 4.dp,
                            iconUrl = pf.iconUrl,
                            brandColorHex = pf.brandColor,
                            glyph = pf.glyph,
                        )
                    }
                    Text(
                        text = if (playlistCount > 0) "已同步 $playlistCount 个歌单" else "${loggedInPlatforms.size} 个账号已连接",
                        color = spec.secondaryInk,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            } else {
                Text(
                    text = if (installedPlatformCount > 0) "登录账号同步云端歌单" else "添加音乐平台，连接你的曲库",
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronRight,
            tint = spec.mutedInk,
            size = 13.dp,
            contentDescription = "管理音乐平台与账号",
        )
    }
}

/** 极简三宫格个人音乐资产入口（我喜欢的 / 最近播放 / 本地音乐）：轻盈平铺无外框嵌套，零截断。 */
@Composable
fun ProfileQuickAssetStrip(
    likedCount: String,
    recentCount: Int,
    localCount: Int,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenLiked: () -> Unit,
    onOpenRecent: () -> Unit,
    onOpenLocal: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        ProfileAssetTile(
            title = "我喜欢的",
            countText = likedCount,
            icon = CodaIconKind.Liked,
            tint = if (isLight) Color(0xFFE11D48) else Color(0xFFFB7185),
            spec = spec,
            modifier = Modifier.weight(1f),
            onClick = onOpenLiked,
        )
        ProfileAssetTile(
            title = "最近播放",
            countText = "$recentCount 首",
            icon = CodaIconKind.Report,
            tint = if (isLight) Color(0xFF2563EB) else Color(0xFF60A5FA),
            spec = spec,
            modifier = Modifier.weight(1f),
            onClick = onOpenRecent,
        )
        ProfileAssetTile(
            title = "本地音乐",
            countText = "$localCount 首",
            icon = CodaIconKind.LocalMusic,
            tint = if (isLight) Color(0xFF059669) else Color(0xFF34D399),
            spec = spec,
            modifier = Modifier.weight(1f),
            onClick = onOpenLocal,
        )
    }
}

@Composable
private fun ProfileAssetTile(
    title: String,
    countText: String,
    icon: CodaIconKind,
    tint: Color,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val shape = IosSquircleShape(16.dp)
    Column(
        modifier = modifier
            .clip(shape)
            .background(spec.surfaceCardBg)
            .then(if (!spec.isLight) Modifier.border(0.7.dp, spec.surfaceBorder, shape) else Modifier)
            .iosTactileClickable(pressedScale = 0.96f, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .size(30.dp)
                .clip(IosSquircleShape(9.dp))
                .background(tint.copy(alpha = 0.15f)),
            contentAlignment = Alignment.Center,
        ) {
            CodaIcon(kind = icon, tint = tint, size = 16.dp, active = true)
        }
        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(
                text = title,
                color = spec.foregroundInk,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = countText,
                color = spec.mutedInk,
                fontSize = 11.5.sp,
                maxLines = 1,
                softWrap = false,
            )
        }
    }
}

/** 个人音乐资产二级曲目页（我喜欢的 / 最近播放 / 本地音乐）。 */
@Composable
fun ProfileTrackCollectionSubpage(
    title: String,
    emptyTitle: String,
    emptyHint: String,
    tracks: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onBack: () -> Unit,
    onPlayTrack: (Int) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
    onImportLocal: (() -> Unit)? = null,
    headerContent: @Composable () -> Unit = {},
    onMore: (() -> Unit)? = null,
) {
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomInset = rememberPageBottomInset()

    Column(modifier = Modifier.fillMaxSize()) {
        ProfileSubpageHeader(
            title = title,
            isLight = isLight,
            spec = spec,
            onBack = onBack,
            trailingAction = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (onImportLocal != null) {
                        Box(
                            modifier = Modifier
                                .iosTactileClickable(onClick = onImportLocal)
                                .compactGlass(spec.isLight)
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                        ) {
                            Text(
                                text = "导入音频",
                                color = spec.secondaryCtaFg,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                    if (tracks.isNotEmpty()) {
                        Row(
                            modifier = Modifier
                                .iosTactileClickable { onPlayTrack(0) }
                                .compactGlass(spec.isLight)
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            CodaSfIcon(glyph = CodaSfGlyph.Play, tint = spec.platformAccent, size = 11.dp)
                            Text(
                                text = "播放",
                                color = spec.platformAccent,
                                fontSize = 12.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            },
        )

        headerContent()
        if (tracks.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(bottom = bottomInset)
                    .verticalScroll(rememberScrollState())
                    .padding(20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
            ) {
                CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 34.dp)
                Text(emptyTitle, textAlign = TextAlign.Center, color = spec.foregroundInk, fontSize = 15.5.sp, fontWeight = FontWeight.SemiBold)
                Text(emptyHint, textAlign = TextAlign.Center, color = spec.secondaryInk, fontSize = 13.sp, lineHeight = 19.sp)
                if (onImportLocal != null) {
                    Spacer(modifier = Modifier.height(6.dp))
                    Box(
                        modifier = Modifier
                            .iosTactileClickable(onClick = onImportLocal)
                            .compactGlass(spec.isLight)
                            .padding(horizontal = 18.dp, vertical = 9.dp),
                    ) {
                        Text(
                            text = "选择本机音频文件",
                            color = spec.platformAccent,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
        } else {
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(top = 6.dp, bottom = bottomInset),
            ) {
                itemsIndexed(tracks, key = { idx, s -> "prof-col-${s.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        isLight = isLight,
                        onPlay = { onPlayTrack(idx) },
                        onEnqueueNext = { onEnqueueNext(song) },
                        showDivider = idx + 1 < tracks.size,
                    )
                }
                if (onMore != null) item(key = "more") {
                    androidx.compose.runtime.LaunchedEffect(tracks.size) { onMore() }
                }
            }
        }
    }
}

@Composable
fun ProfilePlaylistListRow(
    playlist: PlaylistItemModel,
    isActive: Boolean,
    isPlaying: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpen: () -> Unit,
    onPlay: () -> Unit,
    showDivider: Boolean = true,
) {
    val coverBmp = rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey)
    val coverShape = IosSquircleShape(12.dp)
    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(IosSquircleShape(14.dp))
                .iosTactileClickable(pressedScale = 0.985f, onClick = onOpen)
                .padding(horizontal = 2.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(54.dp)
                    .clip(coverShape)
                    .background(spec.inputBg)
                    .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, coverShape) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                if (coverBmp != null) {
                    Image(
                        bitmap = coverBmp,
                        contentDescription = playlist.name,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 20.dp)
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    text = playlist.name,
                    color = if (isActive) spec.activeAccent else spec.foregroundInk,
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val meta = buildString {
                    if (playlist.sourceName.isNotBlank()) append(playlist.sourceName)
                    if (playlist.trackCount > 0) {
                        if (isNotEmpty()) append(" · ")
                        append("${playlist.trackCount} 首歌曲")
                    }
                }.ifBlank { playlist.groupName }
                Text(
                    text = meta,
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            CardPlayOrbButton(
                isPlayingActive = isActive && isPlaying,
                isLight = isLight,
                onClick = onPlay,
                size = 34.dp,
            )
        }
        if (showDivider) {
            HorizontalDivider(
                color = spec.dividerColor,
                thickness = 0.6.dp,
                modifier = Modifier.padding(start = 68.dp),
            )
        }
    }
}
