// 账号叠卡视觉面与可收起标题栏：仅使用插件通用元数据色与头像，缺失平滑回退且保持高对比无粗框。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel

internal val DECK_CARD_CORNER = 16.dp

/** 可收起/展开的「已安装」账号分区标题：严格保持原有 12dp 左右基线与数量读数。 */
@Composable
internal fun SourceDeckHeading(
    title: String,
    sourceCount: Int,
    expanded: Boolean,
    spec: LiquidGlassSpec,
    onToggle: () -> Unit,
) {
    val collapsible = sourceCount > 1
    val toggleModifier = if (collapsible) {
        Modifier
            .iosTactileClickable(
                pressedScale = 0.99f,
                role = Role.Button,
                onClickLabel = if (expanded) "收起已安装音源" else "展开已安装音源",
                onClick = onToggle,
            )
            .semantics {
                stateDescription = if (expanded) "已展开" else "已收起"
            }
    } else {
        Modifier
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp)
            .heightIn(min = if (collapsible) 36.dp else 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .then(toggleModifier)
                .heightIn(min = if (collapsible) 36.dp else 20.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = title,
                color = spec.foregroundInk,
                fontSize = 14.sp,
                fontWeight = FontWeight.Medium,
            )
            if (collapsible && expanded) {
                Row(
                    modifier = Modifier
                        .clip(IosSquircleShape(99.dp))
                        .background(spec.foregroundInk.copy(alpha = if (spec.isLight) 0.06f else 0.11f))
                        .padding(horizontal = 7.dp, vertical = 2.5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Text(
                        text = "收起",
                        color = spec.indexMuted,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronDown,
                        tint = spec.indexMuted,
                        size = 9.5.dp,
                        modifier = Modifier.graphicsLayer { rotationZ = 180f },
                    )
                }
            }
        }
        Spacer(Modifier.weight(1f))
        if (sourceCount > 0 && LocalDensity.current.fontScale <= 1.2f) {
            Text(
                text = "$sourceCount SOURCES",
                fontSize = 11.sp,
                fontFamily = FontFamily.Monospace,
                color = spec.indexMuted,
            )
        }
    }
}

/** 通用元数据取色账号卡面：不透明实底防叠层透字 + 平台通透渐变 + 头像层次 + 发丝级微边光。 */
@Composable
internal fun SourceDeckCardFace(
    source: InstalledSource,
    primary: Boolean,
    spec: LiquidGlassSpec,
    contentAlphaProvider: () -> Float,
    modifier: Modifier = Modifier,
    bodyModifier: Modifier = Modifier,
    trailing: @Composable () -> Unit,
) {
    val account = source.account
    val entry = source.entry
    val brandHex = account?.brandColor?.takeIf { it.isNotBlank() } ?: entry?.brandColor
    val brand = remember(brandHex, spec.isLight) { resolveGenericBrandColor(brandHex, spec.isLight) }
    val enabled = account?.enabled ?: true
    val loggedIn = account?.loggedIn == true && account.sessionError.isNullOrBlank()
    val hasError = !account?.sessionError.isNullOrBlank()
    val status = accountStatus(account)
    val shape = remember { IosSquircleShape(DECK_CARD_CORNER) }

    val baseFill = remember(brand, spec.isLight, loggedIn, enabled) {
        if (spec.isLight) {
            lerp(Color(0xFFFCFDFE), brand, if (!enabled) 0.02f else if (loggedIn) 0.08f else 0.04f)
        } else {
            lerp(Color(0xFF12141B), brand, if (!enabled) 0.10f else if (loggedIn) 0.36f else 0.18f)
        }
    }
    val glowHighlight = remember(brand) { lerp(brand, Color.White, 0.34f) }
    val primaryGlowAlpha = when {
        !enabled -> if (spec.isLight) 0.07f else 0.15f
        loggedIn -> if (spec.isLight) 0.36f else 0.62f
        else -> if (spec.isLight) 0.18f else 0.32f
    }
    val secondaryGlowAlpha = primaryGlowAlpha * 0.56f
    val rimStart = if (spec.isLight) Color.White.copy(alpha = 0.94f) else Color.White.copy(alpha = 0.38f)
    val rimMid = glowHighlight.copy(alpha = if (spec.isLight) 0.22f else if (loggedIn) 0.30f else 0.18f)
    val rimEnd = if (spec.isLight) brand.copy(alpha = if (loggedIn) 0.28f else 0.16f) else Color.Black.copy(alpha = 0.24f)
    val titleColor = if (spec.isLight) lerp(Color(0xFF0F1117), brand, 0.12f) else Color.White
    val subColor = if (spec.isLight) lerp(Color(0xFF3F4450), brand, 0.10f) else Color(0xD9F4F7FC)

    Box(
        modifier = modifier
            .fillMaxWidth()
            .graphicsLayer {
                shadowElevation = if (spec.isLight) 5.dp.toPx() else 8.dp.toPx()
                this.shape = shape
                clip = false
                ambientShadowColor = if (spec.isLight) brand.copy(alpha = 0.26f) else Color.Black
                spotShadowColor = if (spec.isLight) brand.copy(alpha = 0.30f) else brand.copy(alpha = 0.38f)
            }
            .clip(shape)
            .background(baseFill)
            .drawBehind {
                val radiusPrimary = size.width * 0.92f
                val radiusSecondary = size.width * 0.78f
                drawRect(
                    brush = Brush.radialGradient(
                        0f to glowHighlight.copy(alpha = primaryGlowAlpha),
                        0.48f to brand.copy(alpha = primaryGlowAlpha * 0.48f),
                        1f to Color.Transparent,
                        center = Offset(size.width * 0.12f, size.height * 0.12f),
                        radius = radiusPrimary,
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        0f to glowHighlight.copy(alpha = secondaryGlowAlpha),
                        0.56f to brand.copy(alpha = secondaryGlowAlpha * 0.34f),
                        1f to Color.Transparent,
                        center = Offset(size.width * 0.90f, size.height * 0.20f),
                        radius = radiusSecondary,
                    ),
                )
                drawRect(
                    brush = Brush.verticalGradient(
                        0f to Color.White.copy(alpha = if (spec.isLight) 0.70f else 0.22f),
                        0.36f to Color.White.copy(alpha = if (spec.isLight) 0.16f else 0.04f),
                        0.64f to Color.Transparent,
                        1f to Color.Black.copy(alpha = if (spec.isLight) 0.03f else 0.20f),
                    ),
                )
                val outline = shape.createOutline(size, layoutDirection, this)
                drawOutline(
                    outline = outline,
                    brush = Brush.linearGradient(
                        0f to rimStart,
                        0.48f to rimMid,
                        1f to rimEnd,
                        start = Offset.Zero,
                        end = Offset(size.width, size.height),
                    ),
                    style = Stroke(width = 0.85.dp.toPx()),
                )
            },
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = contentAlphaProvider().coerceIn(0f, 1f) }
                .padding(end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .then(bodyModifier)
                    .padding(start = 11.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(9.dp),
            ) {
                SourceDeckAvatar(
                    source = source,
                    account = account,
                    brand = brand,
                    loggedIn = loggedIn,
                    hasUpdate = entry?.updateAvailable == true,
                    spec = spec,
                )

                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        SourceDeckPlatformGlyph(
                            sourceId = account?.sourceId ?: source.id,
                            name = source.name,
                            iconUrl = account?.iconUrl ?: entry?.iconUrl,
                            brandColorHex = brandHex,
                            brand = brand,
                            glyph = account?.glyph ?: entry?.glyph,
                            isLight = spec.isLight,
                        )
                        Text(
                            text = source.name,
                            color = titleColor,
                            fontSize = 14.5.sp,
                            lineHeight = 18.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        if (primary) {
                            Box(
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .background(
                                        if (spec.isLight) brand.copy(alpha = 0.16f)
                                        else Color.White.copy(alpha = 0.22f),
                                    )
                                    .padding(horizontal = 5.5.dp, vertical = 1.5.dp),
                            ) {
                                Text(
                                    text = "主音源",
                                    color = if (spec.isLight) titleColor else Color.White,
                                    fontSize = 9.5.sp,
                                    lineHeight = 11.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.5.dp),
                    ) {
                        val dotColor = when {
                            !enabled -> spec.mutedInk.copy(alpha = 0.55f)
                            hasError -> Color(0xFFF59E0B)
                            loggedIn -> Color(0xFF22C55E)
                            else -> null
                        }
                        if (dotColor != null) {
                            Box(
                                modifier = Modifier
                                    .size(5.5.dp)
                                    .clip(CircleShape)
                                    .background(dotColor),
                            )
                        }
                        Text(
                            text = status,
                            color = subColor,
                            fontSize = 11.5.sp,
                            lineHeight = 15.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            trailing()
        }
    }
}

@Composable
private fun SourceDeckAvatar(
    source: InstalledSource,
    account: PlatformAccountModel?,
    brand: Color,
    loggedIn: Boolean,
    hasUpdate: Boolean,
    spec: LiquidGlassSpec,
) {
    val avatarBmp = rememberCachedArtwork(
        account?.avatarUrl?.takeIf { loggedIn && it.isNotBlank() },
        "deck-avatar-${account?.sourceId ?: source.id}",
        48,
    )
    val ringColor = if (spec.isLight) Color.White.copy(alpha = 0.90f) else Color.White.copy(alpha = 0.52f)
    val dashColor = if (spec.isLight) brand.copy(alpha = 0.44f) else Color.White.copy(alpha = 0.48f)
    val guestTint = if (spec.isLight) brand.copy(alpha = 0.82f) else Color.White.copy(alpha = 0.84f)

    Box(modifier = Modifier.size(36.dp)) {
        if (loggedIn) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(CircleShape)
                    .background(brand.copy(alpha = if (spec.isLight) 0.85f else 0.72f))
                    .border(1.dp, ringColor, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                if (avatarBmp != null) {
                    Image(
                        bitmap = avatarBmp,
                        contentDescription = account?.nickname?.ifBlank { source.name },
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    val initial = (account?.nickname?.takeIf { it.isNotBlank() } ?: source.name).take(1).uppercase()
                    Text(
                        text = initial.ifEmpty { "乐" },
                        color = Color.White,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        } else {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(CircleShape)
                    .background(
                        if (spec.isLight) brand.copy(alpha = 0.08f)
                        else Color.White.copy(alpha = 0.10f),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    val strokePx = 1.15.dp.toPx()
                    drawCircle(
                        color = dashColor,
                        radius = size.minDimension * 0.5f - strokePx,
                        style = Stroke(
                            width = strokePx,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(5.5f, 4.5f), 0f),
                        ),
                    )
                }
                CodaSfIcon(
                    glyph = CodaSfGlyph.Person,
                    tint = guestTint,
                    size = 16.dp,
                )
            }
        }

        if (hasUpdate) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .size(8.dp)
                    .background(spec.platformAccent, CircleShape)
                    .semantics { contentDescription = "有可用更新" },
            )
        }
    }
}

/** 叠卡标题行微标：优先渲染插件 iconUrl 图标，缺失时按深浅卡面提供高对比单字胶囊（零平台硬编码）。 */
@Composable
private fun SourceDeckPlatformGlyph(
    sourceId: String,
    name: String,
    iconUrl: String?,
    brandColorHex: String?,
    brand: Color,
    glyph: String?,
    isLight: Boolean,
) {
    if (!iconUrl.isNullOrBlank()) {
        PlatformLogoIcon(
            sourceId = sourceId,
            name = name,
            size = 15.dp,
            radius = 4.dp,
            iconUrl = iconUrl,
            brandColorHex = brandColorHex,
            glyph = glyph,
        )
        return
    }
    val label = glyph?.trim()?.takeIf { it.isNotEmpty() }?.take(1)
        ?: name.trim().take(1).ifEmpty { "源" }
    val chipBg = if (isLight) brand.copy(alpha = 0.16f) else Color.White.copy(alpha = 0.22f)
    val chipFg = if (isLight) lerp(brand, Color(0xFF0F1117), 0.22f) else Color.White
    Box(
        modifier = Modifier
            .size(15.dp)
            .clip(IosSquircleShape(4.dp))
            .background(chipBg),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = chipFg,
            fontSize = 9.sp,
            lineHeight = 10.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
        )
    }
}

/** 已登录展开卡右侧的克制状态圆标（仅作视觉层次提示，不占用筛选勾选语义）。 */
@Composable
internal fun SourceDeckLoggedBadge(brand: Color, isLight: Boolean) {
    val bg = if (isLight) brand.copy(alpha = 0.14f) else Color.White.copy(alpha = 0.90f)
    val fg = if (isLight) brand else brand
    Box(
        modifier = Modifier
            .size(22.dp)
            .clip(CircleShape)
            .background(bg),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(modifier = Modifier.size(11.dp)) {
            val stroke = Stroke(
                width = 1.9.dp.toPx(),
                cap = androidx.compose.ui.graphics.StrokeCap.Round,
                join = androidx.compose.ui.graphics.StrokeJoin.Round,
            )
            val path = androidx.compose.ui.graphics.Path().apply {
                moveTo(size.width * 0.14f, size.height * 0.52f)
                lineTo(size.width * 0.42f, size.height * 0.80f)
                lineTo(size.width * 0.88f, size.height * 0.22f)
            }
            drawPath(path = path, color = fg, style = stroke)
        }
    }
}
