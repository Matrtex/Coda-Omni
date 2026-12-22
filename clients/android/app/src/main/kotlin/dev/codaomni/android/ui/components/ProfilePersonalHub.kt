// Android 移动端「我的」页个人音乐资产入口卡片与二级曲目子页（我喜欢的音乐、最近播放、本地无损、听歌概览）。

package dev.codaomni.android.ui.components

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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.ListeningReportModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel

enum class ProfileSubpage {
    NONE,
    LIKED,
    RECENT,
    LOCAL,
    SETTINGS,
}

@Composable
fun ProfileHeaderHubCard(
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    loggedInCount: Int,
    installedPlatformCount: Int,
    likedCount: Int,
    romName: String,
    notifGranted: Boolean,
    batteryOk: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    primaryBtnColors: ButtonColors,
    secondaryBtnColors: ButtonColors,
    onImportLocalAudio: () -> Unit,
    onRefreshAll: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenNotificationSettings: () -> Unit,
    onOpenBatterySettings: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .iosLiquidGlass(
                cornerRadius = 20.dp,
                tintAlpha = if (isLight) 0.84f else 0.40f,
                elevation = if (isLight) 10.dp else 8.dp,
                isLight = isLight,
            )
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(46.dp)
                    .clip(CircleShape)
                    .background(spec.inputBg),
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
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                    )
                } else {
                    CodaIcon(kind = CodaIconKind.Platforms, tint = spec.secondaryInk, size = 22.dp)
                }
            }
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = loggedInAccount?.nickname?.ifBlank { "已登录听友" } ?: "访客畅听模式",
                    color = spec.foregroundInk,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = if (loggedInCount > 0) {
                        "已连接 $loggedInCount 个音乐平台 · 喜爱 $likedCount 首"
                    } else if (installedPlatformCount > 0) {
                        "已下载 $installedPlatformCount 个平台插件 · 登录可同步个人歌单"
                    } else {
                        "纯净播放器 · 在下方插件中心按需点击下载平台"
                    },
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        HorizontalDivider(color = spec.dividerColor, thickness = 0.7.dp)

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            QuickToolTile(
                label = "导入本地音频",
                spec = spec,
                modifier = Modifier.weight(1f),
                onClick = onImportLocalAudio,
            ) {
                CodaIcon(kind = CodaIconKind.LocalMusic, tint = spec.foregroundInk, size = 18.dp)
            }
            QuickToolTile(
                label = "刷新全源",
                spec = spec,
                modifier = Modifier.weight(1f),
                onClick = onRefreshAll,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Refresh,
                    tint = if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80),
                    size = 17.dp,
                    contentDescription = "刷新",
                )
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(IosSquircleShape(14.dp))
                .background(spec.surfaceCardBg)
                .clickable(onClick = onOpenSettings)
                .padding(horizontal = 12.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodaIcon(kind = CodaIconKind.Settings, tint = spec.foregroundInk, size = 18.dp)
            Spacer(modifier = Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("设置与关于", color = spec.foregroundInk, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
                Text(
                    text = "$romName · 版本检查与系统播控适配",
                    color = spec.secondaryInk,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronRight,
                tint = spec.mutedInk,
                size = 14.dp,
                contentDescription = "进入设置",
            )
        }

        if (!notifGranted || !batteryOk) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (!notifGranted) {
                    Button(
                        onClick = onOpenNotificationSettings,
                        shape = IosSquircleShape(99.dp),
                        colors = primaryBtnColors,
                    ) { Text("开启通知/灵动岛", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold) }
                }
                if (!batteryOk) {
                    Button(
                        onClick = onOpenBatterySettings,
                        shape = IosSquircleShape(99.dp),
                        colors = secondaryBtnColors,
                    ) { Text("后台防杀白名单", fontSize = 11.5.sp) }
                }
            }
        }
    }
}

@Composable
fun ProfilePersonalAssetCard(
    report: ListeningReportModel,
    likedCount: Int,
    recentCount: Int,
    localCount: Int,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onOpenSubpage: (ProfileSubpage) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .iosLiquidGlass(
                cornerRadius = 20.dp,
                tintAlpha = if (isLight) 0.84f else 0.40f,
                elevation = if (isLight) 10.dp else 8.dp,
                isLight = isLight,
            )
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 顶部 3 格轻听歌概览（累计播放 / 收听分钟 / 最常听）
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            CompactStatPill(
                value = report.totalPlays.toString(),
                label = "播放次",
                spec = spec,
                modifier = Modifier.weight(1f),
            )
            CompactStatPill(
                value = "${report.totalMinutes}",
                label = "分钟",
                spec = spec,
                modifier = Modifier.weight(1f),
            )
            CompactStatPill(
                value = report.topArtist,
                label = "常听",
                spec = spec,
                modifier = Modifier.weight(1f),
            )
        }

        // 个人音乐资产 3 宫格入口（我喜欢的音乐 / 最近播放 / 本地无损）
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            PersonalAssetTile(
                title = "我喜欢的",
                subtitle = "$likedCount 首",
                icon = CodaIconKind.Liked,
                iconTint = if (isLight) Color(0xFFE11D48) else Color(0xFFFB7185),
                spec = spec,
                modifier = Modifier.weight(1f),
                onClick = { onOpenSubpage(ProfileSubpage.LIKED) },
            )
            PersonalAssetTile(
                title = "最近播放",
                subtitle = "$recentCount 首",
                icon = CodaIconKind.Report,
                iconTint = if (isLight) Color(0xFF2563EB) else Color(0xFF60A5FA),
                spec = spec,
                modifier = Modifier.weight(1f),
                onClick = { onOpenSubpage(ProfileSubpage.RECENT) },
            )
            PersonalAssetTile(
                title = "本地无损",
                subtitle = "$localCount 首",
                icon = CodaIconKind.LocalMusic,
                iconTint = if (isLight) Color(0xFF059669) else Color(0xFF34D399),
                spec = spec,
                modifier = Modifier.weight(1f),
                onClick = { onOpenSubpage(ProfileSubpage.LOCAL) },
            )
        }
    }
}

@Composable
private fun CompactStatPill(
    value: String,
    label: String,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(IosSquircleShape(13.dp))
            .background(spec.surfaceCardBg)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(
            text = value.ifBlank { "—" },
            color = spec.foregroundInk,
            fontSize = 14.5.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = label,
            color = spec.secondaryInk,
            fontSize = 10.5.sp,
            maxLines = 1,
        )
    }
}

@Composable
private fun PersonalAssetTile(
    title: String,
    subtitle: String,
    icon: CodaIconKind,
    iconTint: Color,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    Column(
        modifier = modifier
            .clip(IosSquircleShape(14.dp))
            .background(spec.surfaceCardBg)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 11.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            modifier = Modifier
                .size(28.dp)
                .clip(IosSquircleShape(8.dp))
                .background(iconTint.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            CodaIcon(kind = icon, tint = iconTint, size = 15.dp)
        }
        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
            Text(
                text = title,
                color = spec.foregroundInk,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = subtitle,
                color = spec.secondaryInk,
                fontSize = 11.sp,
                maxLines = 1,
            )
        }
    }
}

@Composable
fun ProfileTrackCollectionSubpage(
    title: String,
    emptyTitle: String,
    emptyHint: String,
    tracks: List<SongModel>,
    activeSongKey: String?,
    isPlaying: Boolean,
    isLight: Boolean,
    showImportAction: Boolean = false,
    onBack: () -> Unit,
    onImportLocalAudio: () -> Unit = {},
    onPlayTracks: (List<SongModel>, Int, String?) -> Unit,
    onEnqueueNext: (SongModel) -> Unit,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val topInset = rememberPageTopInset()
    val listState = rememberLazyListState()
    SyncLiquidGlassScroll(listState)
    val bottomPadding = rememberPageScrollPadding().calculateBottomPadding()

    Column(
        modifier = Modifier.fillMaxSize().padding(top = topInset),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                modifier = Modifier
                    .clip(IosSquircleShape(99.dp))
                    .background(spec.surfaceCardBg)
                    .clickable(onClick = onBack)
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronLeft,
                    tint = spec.foregroundInk,
                    size = 14.dp,
                    contentDescription = "返回我的",
                )
                Text(
                    text = "$title · ${tracks.size}",
                    color = spec.foregroundInk,
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }

            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (showImportAction) {
                    Row(
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(spec.surfaceCardBg)
                            .clickable(onClick = onImportLocalAudio)
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "导入音频",
                            color = spec.foregroundInk,
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
                if (tracks.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(spec.primaryCtaBg)
                            .clickable { onPlayTracks(tracks, 0, null) }
                            .padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Play,
                            tint = spec.primaryCtaFg,
                            size = 13.dp,
                            contentDescription = "全部播放",
                        )
                        Text(
                            text = "播放全部",
                            color = spec.primaryCtaFg,
                            fontSize = 12.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
        }

        if (tracks.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .iosLiquidGlass(
                        cornerRadius = 18.dp,
                        tintAlpha = if (isLight) 0.84f else 0.40f,
                        elevation = 8.dp,
                        isLight = isLight,
                    )
                    .padding(horizontal = 18.dp, vertical = 22.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = emptyTitle,
                    color = spec.foregroundInk,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = emptyHint,
                    color = spec.secondaryInk,
                    fontSize = 12.5.sp,
                    lineHeight = 18.sp,
                )
            }
        } else {
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize(),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                itemsIndexed(tracks, key = { idx, s -> "sub-${s.songKey}-$idx" }) { idx, song ->
                    TrackItemRow(
                        song = song,
                        isLight = isLight,
                        isActive = activeSongKey == song.songKey,
                        isPlaying = isPlaying,
                        onPlay = { onPlayTracks(tracks, idx, null) },
                        onEnqueueNext = { onEnqueueNext(song) },
                    )
                }
                item(key = "sub-bottom-pad") {
                    Spacer(modifier = Modifier.height(bottomPadding))
                }
            }
        }
    }
}
