// 自建歌单共享封面与操作控件：大封面柔和遮罩自选封面、方形缩略图与等宽中性功能格。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.PlaylistCoverCodec
import dev.codaomni.shared.PlaylistCoverImage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** 自建歌单详情页与弹窗共用的大封面及同心连续曲率标尺。 */
internal object LocalPlaylistLayoutTokens {
    val DetailCoverSize = 184.dp
    val DetailCoverRadius = 24.dp
    val DialogCoverSize = 168.dp
    val DialogCoverRadius = 22.dp
    val PrimaryPlayRadius = 14.dp
    val ActionTileRadius = IndexRadii.MediumCard
}

/** 封面无自定义图或处于编辑封面态时，显示柔和遮盖层与居中 + 选图图标。 */
internal fun shouldShowCoverPickerOverlay(hasCustomCover: Boolean, isEditingCover: Boolean): Boolean =
    !hasCustomCover || isEditingCover

/** 大尺寸连续曲率圆角封面：无自选封面或编辑态时叠加柔和半透遮罩 + 居中 + 图标，点封面直接选图或换图。 */
@Composable
internal fun PlaylistEditableCover(
    customCover: PlaylistCoverImage?,
    coverBitmap: ImageBitmap?,
    size: Dp,
    cornerRadius: Dp,
    isEditingCover: Boolean,
    spec: LiquidGlassSpec,
    onPickCover: () -> Unit,
    onResetCover: (() -> Unit)? = null,
    showMenuWhenHasCover: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val hasCustomCover = customCover != null
    val showOverlay = shouldShowCoverPickerOverlay(hasCustomCover, isEditingCover)
    var coverMenuOpen by remember { mutableStateOf(false) }
    val shape = IosSquircleShape(cornerRadius)
    val placeholderGradient = if (spec.isLight) {
        Brush.linearGradient(listOf(Color(0xFFECEEF3), Color(0xFFDFE3EC)))
    } else {
        Brush.linearGradient(listOf(Color(0xFF2C2E38), Color(0xFF1F212A)))
    }
    val borderColor = if (spec.isLight) Color(0x18141518) else Color(0x22FFFFFF)
    val plusBadgeSize = if (size >= 180.dp) 54.dp else 48.dp
    val plusGlyphSize = if (size >= 180.dp) 24.dp else 22.dp

    Box(modifier = modifier, contentAlignment = Alignment.Center) {
        Box(
            modifier = Modifier
                .size(size)
                .shadow(
                    elevation = if (spec.isLight) 16.dp else 20.dp,
                    shape = shape,
                    clip = false,
                    spotColor = Color.Black.copy(alpha = if (spec.isLight) 0.16f else 0.42f),
                )
                .clip(shape)
                .background(placeholderGradient)
                .border(0.75.dp, borderColor, shape)
                .semantics { contentDescription = if (hasCustomCover) "更换歌单封面" else "自选歌单封面" }
                .iosTactileClickable(pressedScale = 0.97f, role = Role.Button) {
                    if (hasCustomCover && showMenuWhenHasCover && onResetCover != null) {
                        coverMenuOpen = true
                    } else {
                        onPickCover()
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            if (coverBitmap != null) {
                Image(
                    bitmap = coverBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else if (!showOverlay) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.MusicNote,
                    tint = spec.foregroundInk.copy(alpha = if (spec.isLight) 0.13f else 0.16f),
                    size = size * 0.42f,
                )
            }

            if (showOverlay) {
                val scrimColor = when {
                    coverBitmap != null -> Color.Black.copy(alpha = 0.30f)
                    spec.isLight -> Color.White.copy(alpha = 0.22f)
                    else -> Color.Black.copy(alpha = 0.22f)
                }
                val badgeBg = when {
                    coverBitmap != null -> Color.Black.copy(alpha = 0.36f)
                    spec.isLight -> Color.White.copy(alpha = 0.80f)
                    else -> Color.White.copy(alpha = 0.16f)
                }
                val badgeBorder = if (coverBitmap != null || !spec.isLight) {
                    Color.White.copy(alpha = 0.34f)
                } else {
                    Color(0x1C141518)
                }
                val plusTint = if (coverBitmap != null) Color.White else spec.foregroundInk
                Box(
                    modifier = Modifier.fillMaxSize().background(scrimColor),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(plusBadgeSize)
                            .clip(CircleShape)
                            .background(badgeBg)
                            .border(0.75.dp, badgeBorder, CircleShape),
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(glyph = CodaSfGlyph.Plus, tint = plusTint, size = plusGlyphSize)
                    }
                }
            }
        }

        if (showMenuWhenHasCover && onResetCover != null) {
            DropdownMenu(
                expanded = coverMenuOpen,
                onDismissRequest = { coverMenuOpen = false },
                shape = IosSquircleShape(16.dp),
                containerColor = spec.groupPaper,
            ) {
                DropdownMenuItem(
                    text = { Text("更换封面", color = spec.foregroundInk, fontSize = 14.sp) },
                    onClick = { coverMenuOpen = false; onPickCover() },
                )
                DropdownMenuItem(
                    text = { Text("恢复默认封面", color = spec.platformAccent, fontSize = 14.sp) },
                    onClick = { coverMenuOpen = false; onResetCover() },
                )
            }
        }
    }
}

/** 等宽中性哑光玻璃功能格：用于 2–3 个并排工具动作，替代扎堆淡粉红药丸。 */
@Composable
internal fun PlaylistActionTile(
    glyph: CodaSfGlyph,
    label: String,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val shape = IosSquircleShape(LocalPlaylistLayoutTokens.ActionTileRadius)
    val borderColor = if (spec.isLight) Color(0x0E141518) else Color(0x18FFFFFF)
    val contentInk = if (enabled) spec.foregroundInk else spec.mutedInk
    Column(
        modifier = modifier
            .heightIn(min = 66.dp)
            .alpha(if (enabled) 1f else 0.48f)
            .iosTactileClickable(enabled = enabled, pressedScale = 0.96f, role = Role.Button, onClick = onClick)
            .clip(shape)
            .background(spec.groupPaper)
            .border(0.75.dp, borderColor, shape)
            .padding(horizontal = 8.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
    ) {
        CodaSfIcon(glyph = glyph, tint = contentInk, size = 20.dp)
        Text(
            text = label,
            color = contentInk,
            fontSize = 13.sp,
            fontWeight = FontWeight.Medium,
            textAlign = TextAlign.Center,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun PlaylistSquareCover(cover: PlaylistCoverImage?, size: Dp, radius: Dp, fallback: String? = null) {
    val spec = LocalGlassSpec.current
    val shape = IosSquircleShape(radius)
    val bitmap = when {
        cover != null -> key(cover) {
            produceState<ImageBitmap?>(null, cover) {
                value = withContext(Dispatchers.Default) { PlaylistCoverCodec.decodeForDisplay(cover) }
            }.value
        }
        !fallback.isNullOrBlank() -> rememberCachedArtwork(fallback, fallback, targetDp = size.value.toInt())
        else -> null
    }
    val placeholderGradient = if (spec.isLight) {
        Brush.linearGradient(listOf(Color(0xFFECEEF3), Color(0xFFE3E6EE)))
    } else {
        Brush.linearGradient(listOf(Color(0xFF2B2D36), Color(0xFF20222A)))
    }
    val borderColor = if (spec.isLight) Color(0x0F141518) else Color(0x14FFFFFF)
    Box(
        Modifier.size(size).clip(shape).background(placeholderGradient).border(0.5.dp, borderColor, shape),
        contentAlignment = Alignment.Center,
    ) {
        if (bitmap != null) {
            Image(bitmap, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        } else {
            CodaSfIcon(
                glyph = CodaSfGlyph.MusicNote,
                tint = spec.platformAccent.copy(alpha = if (spec.isLight) 0.72f else 0.82f),
                size = size * 0.42f,
            )
        }
    }
}
