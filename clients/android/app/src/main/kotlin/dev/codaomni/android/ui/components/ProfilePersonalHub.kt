// Android 移动端「我的」顶部个人与管理入口卡片及纵向歌单行组件：将平台管理与设置收敛至顶部二级入口，日常聚焦我的歌单。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.shape.CircleShape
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
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel

enum class ProfileSubpage {
    NONE,
    PLATFORM_MANAGER,
    SETTINGS,
}

@Composable
fun ProfileHeaderHubCard(
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    loggedInCount: Int,
    installedPlatformCount: Int,
    romName: String,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onImportLocalAudio: () -> Unit,
    onRefreshAll: () -> Unit,
    onOpenPlatformManager: () -> Unit,
    onOpenSettings: () -> Unit,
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
        verticalArrangement = Arrangement.spacedBy(10.dp),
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
                    text = when {
                        loggedInCount > 0 -> "已登录 $loggedInCount 个音乐平台 · 个人歌单已同步"
                        installedPlatformCount > 0 -> "已安装 $installedPlatformCount 个平台扩展 · 访客音源就绪"
                        else -> "纯净本地播放器 · 可进入平台管理按需下载扩展"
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

        ProfileNavRow(
            title = "音乐平台与账号管理",
            subtitle = when {
                installedPlatformCount > 0 && loggedInCount > 0 -> "已安装 $installedPlatformCount 个平台 · 已登录 $loggedInCount 个账号"
                installedPlatformCount > 0 -> "已安装 $installedPlatformCount 个平台 · 登录账号或按需增删扩展"
                else -> "按需下载开放社区音乐平台扩展与登录账号"
            },
            spec = spec,
            onClick = onOpenPlatformManager,
        ) {
            CodaIcon(kind = CodaIconKind.Platforms, tint = spec.foregroundInk, size = 18.dp)
        }

        ProfileNavRow(
            title = "设置与关于",
            subtitle = "$romName · 版本更新、系统播控与后台保活",
            spec = spec,
            onClick = onOpenSettings,
        ) {
            CodaIcon(kind = CodaIconKind.Settings, tint = spec.foregroundInk, size = 18.dp)
        }
    }
}

@Composable
private fun ProfileNavRow(
    title: String,
    subtitle: String,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
    leadingIcon: @Composable () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(IosSquircleShape(14.dp))
            .background(spec.surfaceCardBg)
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leadingIcon()
        Spacer(modifier = Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(title, color = spec.foregroundInk, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold)
            Text(
                text = subtitle,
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
            contentDescription = title,
        )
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
                .padding(horizontal = 4.dp, vertical = 8.dp),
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
                modifier = Modifier.padding(start = 70.dp),
            )
        }
    }
}
