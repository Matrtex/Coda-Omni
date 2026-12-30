// 账号叠卡 1:1 视觉面与可收起标题栏：非均匀多点弥散色场、连续曲率内侧极细白高光、停用态色彩联动与无障碍语义。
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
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

/** 可收起/展开的账号分区标题：保持 12dp 左右基线、可选排序编辑态与右侧数量/管理入口。 */
@Composable
internal fun SourceDeckHeading(
    title: String,
    sourceCount: Int,
    expanded: Boolean,
    spec: LiquidGlassSpec,
    onToggle: () -> Unit,
    reordering: Boolean = false,
    onToggleReordering: (() -> Unit)? = null,
    horizontalInset: Boolean = true,
    showSourceCount: Boolean = true,
    trailingAction: (@Composable () -> Unit)? = null,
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
            .padding(horizontal = if (horizontalInset) 12.dp else 2.dp)
            .heightIn(min = if (collapsible) 34.dp else 22.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .then(toggleModifier)
                .heightIn(min = if (collapsible) 34.dp else 22.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = title,
                color = if (showSourceCount) spec.foregroundInk else spec.subtitleInk,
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
        if (collapsible && expanded && onToggleReordering != null) {
            Box(
                modifier = Modifier
                    .padding(start = 6.dp)
                    .clip(IosSquircleShape(99.dp))
                    .background(
                        if (reordering) spec.platformAccent.copy(alpha = 0.16f)
                        else spec.foregroundInk.copy(alpha = if (spec.isLight) 0.055f else 0.10f),
                    )
                    .iosTactileClickable(role = Role.Button, onClick = onToggleReordering)
                    .padding(horizontal = 8.dp, vertical = 2.5.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = if (reordering) "完成排序" else "排序",
                    color = if (reordering) spec.platformAccent else spec.indexMuted,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
        }
        Spacer(Modifier.weight(1f))
        if (trailingAction != null) {
            trailingAction()
        } else if (showSourceCount && sourceCount > 0 && LocalDensity.current.fontScale <= 1.2f) {
            Text(
                text = "$sourceCount SOURCES",
                fontSize = 11.sp,
                fontFamily = FontFamily.Monospace,
                color = spec.indexMuted,
            )
        }
    }
}

private fun DrawScope.drawEllipticalGlow(
    center: Offset,
    rx: Float,
    ry: Float,
    color: Color,
    peakAlpha: Float,
    midAlpha: Float,
) {
    if (rx <= 1f || ry <= 1f) return
    val scaleY = ry / rx
    withTransform({ scale(scaleX = 1f, scaleY = scaleY, pivot = center) }) {
        drawCircle(
            brush = Brush.radialGradient(
                0f to color.copy(alpha = peakAlpha),
                0.52f to color.copy(alpha = midAlpha),
                1f to Color.Transparent,
                center = center,
                radius = rx,
            ),
            radius = rx,
            center = center,
        )
    }
}

/** 1:1 通用元数据多点弥散柔光账号卡：左侧透亮、上中深谷、右上光斑、底缘轻压暗、内侧极细白高光、常态零冗余元素。 */
@Composable
internal fun SourceDeckCardFace(
    source: InstalledSource,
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
    val membership = account?.membershipLabel.orEmpty()
    val hasVipDot = loggedIn && membership.isNotBlank() && !membership.contains("非")
    val statusText = remember(account, enabled, loggedIn, hasError) {
        when {
            account == null -> "已安装"
            hasError -> "登录异常"
            loggedIn -> listOf(account.nickname.ifBlank { "已登录" }, account.membershipLabel)
                .filter(String::isNotBlank)
                .joinToString(" · ")
            !enabled || account.supported -> "未登录"
            else -> "无需登录"
        }
    }

    val palette = remember(brand, enabled) { buildSourceDeckFieldPalette(brand, enabled) }
    val shape = remember { IosSquircleShape(DECK_CARD_CORNER) }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .semantics { stateDescription = if (enabled) "已启用" else "已停用" }
            .graphicsLayer {
                shadowElevation = if (spec.isLight) 4.dp.toPx() else 6.dp.toPx()
                this.shape = shape
                clip = false
                ambientShadowColor = if (spec.isLight) palette.shadowTint.copy(alpha = 0.24f) else Color.Black
                spotShadowColor = if (spec.isLight) palette.shadowTint.copy(alpha = 0.30f) else Color.Black.copy(alpha = 0.65f)
            }
            .clip(shape)
            .drawBehind {
                val w = size.width
                val h = size.height
                // 1. 垂直基础色底（绝不整卡降透明，停用态仍保持实底与品牌色相）
                drawRect(
                    brush = Brush.verticalGradient(
                        0f to palette.baseTop,
                        0.52f to palette.baseMid,
                        1f to palette.baseBot,
                    ),
                )
                // 2. 非均匀多点弥散光斑：左亮 -> 上中右低饱和深谷 -> 右上柔光斑
                val glowSpecs = if (enabled) listOf(
                    Triple(Offset(w * 0.05f, h * 0.24f), (w * 0.53f) to (h * 0.90f), Triple(palette.leftGlow, 0.96f, 0.57f)),
                    Triple(Offset(w * 0.65f, h * 0.10f), (w * 0.33f) to (h * 0.88f), Triple(palette.deepPocket, 0.90f, 0.34f)),
                    Triple(Offset(w * 0.97f, h * 0.08f), (w * 0.31f) to (h * 0.78f), Triple(palette.topRightBloom, 0.96f, 0.44f)),
                ) else listOf(
                    Triple(Offset(w * 0.06f, h * 0.24f), (w * 0.46f) to (h * 0.90f), Triple(palette.leftGlow, 0.52f, 0.20f)),
                    Triple(Offset(w * 0.64f, h * 0.12f), (w * 0.34f) to (h * 0.86f), Triple(palette.deepPocket, 0.28f, 0.12f)),
                    Triple(Offset(w * 0.96f, h * 0.10f), (w * 0.30f) to (h * 0.78f), Triple(palette.topRightBloom, 0.50f, 0.18f)),
                )
                for ((center, radii, colAlpha) in glowSpecs) {
                    drawEllipticalGlow(center, radii.first, radii.second, colAlpha.first, colAlpha.second, colAlpha.third)
                }
                // 3. 顶部轻柔折射与底缘轻压暗
                drawRect(
                    brush = Brush.verticalGradient(
                        0f to Color.White.copy(alpha = if (enabled) 0.042f else 0.06f),
                        0.18f to Color.Transparent,
                        0.74f to Color.Transparent,
                        1f to Color.Black.copy(alpha = if (enabled) 0.07f else 0.11f),
                    ),
                )
                // 4. 沿连续曲率内侧的极细半透明白色高光：外半宽由 clip(shape) 裁掉，仅留约 0.32dp 内侧细边光，顶部与四角略亮、底边渐弱
                val outline = shape.createOutline(size, layoutDirection, this)
                val innerStroke = Stroke(width = 0.64.dp.toPx())
                drawOutline(
                    outline = outline,
                    brush = Brush.verticalGradient(
                        0f to Color.White.copy(alpha = if (enabled) 0.075f else 0.055f),
                        0.38f to Color.White.copy(alpha = if (enabled) 0.032f else 0.025f),
                        1f to Color.White.copy(alpha = 0.012f),
                    ),
                    style = innerStroke,
                )
                val cornerR = (h * 0.72f).coerceAtLeast(18f)
                val cornerTopAlpha = if (enabled) 0.11f else 0.08f
                val cornerBotAlpha = if (enabled) 0.046f else 0.035f
                val cornerStroke = Stroke(width = 0.76.dp.toPx())
                val corners = listOf(
                    Triple(Offset(w * 0.02f, h * 0.06f), cornerTopAlpha, cornerR to cornerStroke),
                    Triple(Offset(w * 0.98f, h * 0.06f), cornerTopAlpha, cornerR to cornerStroke),
                    Triple(Offset(w * 0.02f, h * 0.94f), cornerBotAlpha, cornerR * 0.85f to innerStroke),
                    Triple(Offset(w * 0.98f, h * 0.94f), cornerBotAlpha, cornerR * 0.85f to innerStroke),
                )
                for ((center, alpha, specPair) in corners) {
                    drawOutline(
                        outline = outline,
                        brush = Brush.radialGradient(
                            0f to Color.White.copy(alpha = alpha),
                            1f to Color.Transparent,
                            center = center,
                            radius = specPair.first,
                        ),
                        style = specPair.second,
                    )
                }
            },
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = contentAlphaProvider().coerceIn(0f, 1f) },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .then(bodyModifier)
                    .padding(start = 12.5.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(11.5.dp),
            ) {
                SourceDeckAvatar(
                    source = source,
                    account = account,
                    loggedIn = loggedIn,
                    hasUpdate = entry?.updateAvailable == true,
                    spec = spec,
                )

                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        SourceDeckMonochromeGlyph(
                            sourceId = account?.sourceId ?: source.id,
                            name = source.name,
                            iconUrl = account?.iconUrl ?: entry?.iconUrl,
                            glyph = account?.glyph ?: entry?.glyph,
                        )
                        Text(
                            text = source.name,
                            color = Color.White,
                            fontSize = 15.5.sp,
                            lineHeight = 19.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.5.dp),
                    ) {
                        if (loggedIn) {
                            SourceDeckLoginDot(filledVip = hasVipDot)
                        } else if (hasError) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(Color(0xFFF59E0B)),
                            )
                        }
                        Text(
                            text = statusText,
                            color = Color.White.copy(alpha = 0.90f),
                            fontSize = 12.5.sp,
                            lineHeight = 16.sp,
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

/** 1:1 细白边圆头像或虚线访客占位（41.5dp，对齐参考图 110/165 比例）。 */
@Composable
private fun SourceDeckAvatar(
    source: InstalledSource,
    account: PlatformAccountModel?,
    loggedIn: Boolean,
    hasUpdate: Boolean,
    spec: LiquidGlassSpec,
) {
    val avatarBmp = rememberCachedArtwork(
        account?.avatarUrl?.takeIf { loggedIn && it.isNotBlank() },
        "deck-avatar-${account?.sourceId ?: source.id}",
        64,
    )
    Box(modifier = Modifier.size(41.5.dp)) {
        if (loggedIn) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.22f))
                    .border(1.3.dp, Color.White.copy(alpha = 0.92f), CircleShape),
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
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        } else {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center,
            ) {
                Canvas(modifier = Modifier.fillMaxSize()) {
                    val strokePx = 1.35.dp.toPx()
                    drawCircle(
                        color = Color.White.copy(alpha = 0.80f),
                        radius = size.minDimension * 0.5f - strokePx,
                        style = Stroke(
                            width = strokePx,
                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(11f, 8.5f), 0f),
                        ),
                    )
                }
                CodaSfIcon(
                    glyph = CodaSfGlyph.Person,
                    tint = Color.White,
                    size = 20.dp,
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

/** 细白圈登录状态点：含有效会员为绿心细白圈，标准已登录为透明空心细白圈。 */
@Composable
private fun SourceDeckLoginDot(filledVip: Boolean) {
    Canvas(modifier = Modifier.size(9.dp)) {
        val strokePx = 1.75.dp.toPx()
        val r = size.minDimension * 0.5f - strokePx * 0.5f
        if (filledVip) {
            drawCircle(color = Color(0xFF74D274), radius = r)
        }
        drawCircle(
            color = Color.White,
            radius = r,
            style = Stroke(width = strokePx),
        )
    }
}

/** 单色透明平台图形：移除方块字标底；有透明底图标则单色白染，否则渲染细白透明圆圈通用字符。 */
@Composable
private fun SourceDeckMonochromeGlyph(
    sourceId: String,
    name: String,
    iconUrl: String?,
    glyph: String?,
) {
    val logoBmp = rememberCachedArtwork(
        iconUrl?.takeIf { it.isNotBlank() },
        "deck-glyph-$sourceId",
        32,
    )
    val hasTransparentCorner = remember(logoBmp) {
        if (logoBmp == null) false
        else runCatching {
            val ab = logoBmp.asAndroidBitmap()
            if (!ab.hasAlpha()) false
            else {
                val p0 = ab.getPixel(0, 0) ushr 24
                val p1 = ab.getPixel(ab.width - 1, 0) ushr 24
                val p2 = ab.getPixel(0, ab.height - 1) ushr 24
                p0 < 180 || p1 < 180 || p2 < 180
            }
        }.getOrDefault(false)
    }
    if (logoBmp != null) {
        Image(
            bitmap = logoBmp,
            contentDescription = null,
            contentScale = ContentScale.Fit,
            colorFilter = if (hasTransparentCorner) ColorFilter.tint(Color.White, BlendMode.SrcIn) else null,
            modifier = Modifier
                .size(16.5.dp)
                .then(if (!hasTransparentCorner) Modifier.clip(CircleShape) else Modifier),
        )
        return
    }
    val label = glyph?.trim()?.takeIf { it.isNotEmpty() }?.take(1)
        ?: name.trim().take(1).ifEmpty { "♪" }
    Box(
        modifier = Modifier
            .size(16.5.dp)
            .border(1.25.dp, Color.White.copy(alpha = 0.94f), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = Color.White,
            fontSize = 9.sp,
            lineHeight = 10.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            softWrap = false,
        )
    }
}

/** 右侧 22.5dp 圆形状态标：启用（含未登录已启用）为白底珊瑚勾，停用为深色半透圆内白减号。 */
@Composable
internal fun SourceDeckStatusCircle(
    enabled: Boolean,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .size(22.5.dp)
            .clip(CircleShape)
            .background(if (enabled) Color.White else Color(0x4A182018)),
        contentAlignment = Alignment.Center,
    ) {
        if (enabled) {
            Canvas(modifier = Modifier.size(11.dp)) {
                val stroke = Stroke(
                    width = 2.0.dp.toPx(),
                    cap = StrokeCap.Round,
                    join = StrokeJoin.Round,
                )
                val path = Path().apply {
                    moveTo(size.width * 0.14f, size.height * 0.54f)
                    lineTo(size.width * 0.42f, size.height * 0.80f)
                    lineTo(size.width * 0.88f, size.height * 0.22f)
                }
                drawPath(path = path, color = Color(0xFFE05E55), style = stroke)
            }
        } else {
            Canvas(modifier = Modifier.size(11.dp)) {
                val strokePx = 1.9.dp.toPx()
                drawLine(
                    color = Color(0xF2F2F8F4),
                    start = Offset(size.width * 0.18f, size.height * 0.5f),
                    end = Offset(size.width * 0.82f, size.height * 0.5f),
                    strokeWidth = strokePx,
                    cap = StrokeCap.Round,
                )
            }
        }
    }
}
