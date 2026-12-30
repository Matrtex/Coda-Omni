// Android「我的」极简个人中心组件：轻盈账号身份行、三宫格音乐资产入口（我喜欢的/最近播放/本地音乐）、二级曲目页与歌单行。

package dev.codaomni.android.ui.components

import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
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
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.screens.adaptiveRows
import dev.codaomni.android.ui.screens.useTwoColumns
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel

enum class ProfileSubpage {
    NONE,
    LIKED,
    RECENT,
    LOCAL,
    REPORT,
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
            fontSize = 22.sp,
            letterSpacing = (-0.4).sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (title in listOf("设置与关于", "音乐平台与账号", "系统权限", "关于与更新", "听歌报告")) {
            Box(Modifier.size(68.dp, 44.dp).clipToBounds().grooves(spec), contentAlignment = Alignment.Center) {
                IndexMark(spec, size = 24.dp)
            }
        }
        trailingAction?.invoke()
    }
}

@Composable
fun ProfileIdentityStrip(
    loggedInAccount: PlatformAccountModel?,
    loggedInPlatforms: List<PlatformAccountModel>,
    headerAvatarBmp: ImageBitmap?,
    playlistCount: Int,
    installedPlatformCount: Int,
    spec: LiquidGlassSpec,
    onOpenPlatformManager: () -> Unit,
    wide: Boolean = false,
) {
    val cardShape = IosSquircleShape(IndexRadii.GroupCard)
    val hairline = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.045f else 0.065f)
    val avatarRing = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.09f else 0.16f)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .iosTactileClickable(pressedScale = 0.985f, onClick = onOpenPlatformManager)
            .clip(cardShape)
            .background(spec.groupPaper)
            .border(0.5.dp, hairline, cardShape)
            .padding(vertical = if (wide) 18.dp else 11.dp, horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(46.dp)
                .clip(CircleShape)
                .background(spec.pageCanvas)
                .border(0.75.dp, avatarRing, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (headerAvatarBmp != null) {
                Image(
                    bitmap = headerAvatarBmp,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else if (loggedInAccount != null) {
                Text(
                    text = loggedInAccount.nickname.take(1).uppercase().ifEmpty { "乐" },
                    color = spec.foregroundInk,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            } else {
                CodaIcon(kind = CodaIconKind.Platforms, tint = spec.indexMuted, size = 22.dp)
            }
        }

        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = loggedInAccount?.nickname?.ifBlank { "已登录听友" } ?: "点击登录账号",
                color = spec.foregroundInk,
                fontSize = 17.5.sp,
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
                            size = 15.dp,
                            radius = 4.dp,
                            iconUrl = pf.iconUrl,
                            brandColorHex = pf.brandColor,
                            glyph = pf.glyph,
                        )
                    }
                    Text(
                        text = if (playlistCount > 0) "已同步 $playlistCount 个歌单" else "${loggedInPlatforms.size} 个账号已连接",
                        color = spec.subtitleInk,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            } else {
                Text(
                    text = if (installedPlatformCount > 0) "登录账号同步云端歌单" else "添加音乐平台，连接你的曲库",
                    color = spec.subtitleInk,
                    fontSize = 13.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronRight,
            tint = spec.indexMuted.copy(alpha = 0.72f),
            size = 12.5.dp,
            contentDescription = "管理音乐平台与账号",
        )
    }
}

@Composable
fun ProfileQuickAssetStrip(
    likedCount: String,
    recentCount: Int,
    localCount: Int,
    spec: LiquidGlassSpec,
    onOpenLiked: () -> Unit,
    onOpenRecent: () -> Unit,
    onOpenLocal: () -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val stacked = maxWidth < 288.dp * LocalDensity.current.fontScale
        val compact = maxWidth < 340.dp
        val tileShape = IosSquircleShape(IndexRadii.MediumCard)
        val hairline = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.045f else 0.065f)
        @Composable fun tile(title: String, count: String, glyph: CodaSfGlyph, modifier: Modifier, click: () -> Unit) {
            val frame = modifier.iosTactileClickable(pressedScale = .97f, onClick = click)
                .clip(tileShape).background(spec.groupPaper).border(0.5.dp, hairline, tileShape)
                .padding(horizontal = if (compact) 10.dp else 13.dp, vertical = if (compact) 10.dp else 11.dp)
            val icon = @Composable { CodaSfIcon(glyph, spec.platformAccent, 23.dp) }
            val label = @Composable {
                Text(
                    title,
                    color = spec.foregroundInk,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            val value = @Composable {
                Text(
                    count,
                    color = spec.foregroundInk,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                    maxLines = 1,
                    softWrap = false,
                )
            }
            if (stacked) {
                Row(frame.heightIn(min = 26.dp), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    icon()
                    Box(Modifier.weight(1f)) { label() }
                    value()
                }
            } else {
                Column(frame, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        icon()
                        value()
                    }
                    label()
                }
            }
        }
        @Composable fun tiles(frame: Modifier) {
            tile("我喜欢的", likedCount, CodaSfGlyph.HeartFill, frame, onOpenLiked)
            tile("最近播放", "$recentCount", CodaSfGlyph.Timer, frame, onOpenRecent)
            tile("本地音乐", "$localCount", CodaSfGlyph.MusicNote, frame, onOpenLocal)
        }
        if (stacked) Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { tiles(Modifier.fillMaxWidth()) }
        else Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(if (compact) 8.dp else 10.dp)) {
            tiles(Modifier.weight(1f).fillMaxHeight())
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
            val twoColumns = useTwoColumns()
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(top = 6.dp, bottom = bottomInset),
            ) {
                adaptiveRows(tracks, twoColumns, key = { idx, s -> "prof-col-${s.songKey}-$idx" }) { idx, song ->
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
    first: Boolean,
    last: Boolean,
) {
    val coverBmp = rememberCachedArtwork(playlist.coverUrl, playlist.playlistKey, targetDp = 48)
    val coverShape = IosSquircleShape(concentricRadius(IndexRadii.GroupCard, 10.dp))
    // 每行独立懒加载，首尾保留连续圆角，行间用同色底拼合。
    Column(Modifier.fillMaxWidth().drawWithCache {
        val outline = if (first || last) IosSquircleShape(IndexRadii.GroupCard).createOutline(size, layoutDirection, this) else null
        val half = Size(size.width, size.height / 2)
        onDrawBehind {
            if (outline == null) drawRect(spec.groupPaper) else {
                drawOutline(outline, spec.groupPaper)
                if (!first) drawRect(spec.groupPaper, size = half)
                if (!last) drawRect(spec.groupPaper, Offset(0f, half.height), half)
            }
        }
    }) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .iosTactileClickable(pressedScale = 0.985f, onClick = onOpen)
                .padding(start = 14.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(coverShape)
                    .background(spec.pageCanvas),
                contentAlignment = Alignment.Center,
            ) {
                if (coverBmp != null) {
                    Image(
                        bitmap = coverBmp,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(glyph = CodaSfGlyph.MusicNote, tint = spec.mutedInk, size = 20.dp)
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = playlist.name,
                    color = if (isActive) spec.platformAccent else spec.foregroundInk,
                    fontSize = 15.5.sp,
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
                    color = spec.subtitleInk,
                    fontSize = 13.sp,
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
        if (!last) {
            HorizontalDivider(
                color = spec.rule,
                thickness = 0.5.dp,
                modifier = Modifier.padding(start = 74.dp, end = 14.dp),
            )
        }
    }
}
