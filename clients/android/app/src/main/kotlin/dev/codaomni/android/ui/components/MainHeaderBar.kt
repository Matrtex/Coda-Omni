// Android 主页面可折叠顶栏：支持主页大标题滚动吸顶、统一液态玻璃平台快切浮层、目录与个人页快捷操作。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.ui.layout.ContentScale
import androidx.compose.runtime.key
import androidx.compose.foundation.layout.*

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.layout
import kotlin.math.roundToInt
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import dev.codaomni.android.ui.screens.homeHeaderCollapseProgress
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.LocalPane
import dev.codaomni.android.hidePageHeader
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.activity.compose.BackHandler
import dev.codaomni.shared.PlatformAccountModel

@Immutable
data class HeaderPlatformOption(
    val id: String,
    val label: String,
    val iconUrl: String? = null,
    val brandColor: String? = null,
    val glyph: String? = null,
)

@Composable
fun rememberHeaderPlatformOptions(authPlatforms: List<PlatformAccountModel>): List<HeaderPlatformOption> =
    remember(authPlatforms) {
        buildList {
            add(HeaderPlatformOption("aggregate", "全部平台"))
            authPlatforms.filter { it.enabled }.forEach { pf ->
                add(HeaderPlatformOption(pf.sourceId, pf.shortName.ifBlank { pf.name }, pf.iconUrl, pf.brandColor, pf.glyph))
            }
        }
    }

@Composable
fun rememberHomeHeaderCollapse(listState: LazyListState): Float {
    val rangePx = with(LocalDensity.current) { 52.dp.toPx() }
    val progress by remember(listState, rangePx) {
        derivedStateOf {
            homeHeaderCollapseProgress(listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset, rangePx)
        }
    }
    return progress
}

internal typealias PageHeader = @Composable ((@Composable () -> Unit)?) -> Unit
internal val LocalLandscapeHeader = compositionLocalOf<PageHeader?> { null }

@Composable
fun MainHeaderBar(
    activeTab: String,
    isDarkTheme: Boolean,
    isLight: Boolean,
    onThemeButtonPositioned: (Offset) -> Unit,
    onToggleTheme: () -> Unit,
    onOpenPlatformManager: (() -> Unit)? = null,
    onOpenDrawer: () -> Unit,
    collapseProgress: Float = 1f,
    platformOptions: List<HeaderPlatformOption> = emptyList(),
    selectedSourceId: String = "aggregate",
    onSelectSource: ((String) -> Unit)? = null,
    onTitleClick: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
    innerFrame: Modifier = Modifier,
    inlineContent: (@Composable () -> Unit)? = null,
    onOpenLocal: (() -> Unit)? = null,
    onOpenSettings: (() -> Unit)? = null,
    homeAccount: PlatformAccountModel? = null,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val compact = LocalPane.current.landscape
    val chrome = !compact || !hidePageHeader()
    val narrow = LocalPane.current.width < 360.dp
    val isHomeCollapsible = activeTab == "home"
    val clampedCollapse = if (isHomeCollapsible) collapseProgress.coerceIn(0f, 1f) else 1f
    val layout = LocalHomeLayout.current.current
    val expanded = !compact && (layout == HomeLayout.F || clampedCollapse < 1f)
    val canSwitchPlatformInHeader = isHomeCollapsible && platformOptions.isNotEmpty() && onSelectSource != null
    val activePlatform = remember(platformOptions, selectedSourceId) {
        platformOptions.firstOrNull { it.id == selectedSourceId } ?: platformOptions.firstOrNull()
    }
    var platformMenuOpen by remember { mutableStateOf(false) }
    var headerBounds by remember { mutableStateOf(Rect.Zero) }
    var anchorBounds by remember { mutableStateOf(Rect.Zero) }
    val anchor = Modifier.onGloballyPositioned { anchorBounds = it.boundsInRoot() }
    val alignRight by remember { derivedStateOf { anchorBounds.center.x > headerBounds.center.x } }

    BackHandler(platformMenuOpen) { platformMenuOpen = false }
    LaunchedEffect(activeTab, canSwitchPlatformInHeader, layout) {
        platformMenuOpen = false
    }

    // 直接跟随滚动，快速甩动时避免遮罩动画落后于正文。渐隐仅占用控件下方的留白。
    val headerBackdropAlpha = 0.24f + 0.76f * (clampedCollapse * 1.35f).coerceAtMost(1f)
    val fadeHeight = if (compact) 6.dp else if (isHomeCollapsible) 18.dp else 16.dp
    val pageTitle = when (activeTab) {
        "discover" -> "新发现"
        "search" -> "搜索"
        "plugins" -> "我的"
        else -> if (layout == HomeLayout.G) "唱片室" else "主页"
    }

    Column(
        modifier = modifier.fillMaxWidth(),
    ) {
        // 单一连续多段渐变：状态栏与紧凑顶栏在吸顶时完整护字，首页顶部展开态保持轻盈通透。
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .onGloballyPositioned { headerBounds = it.boundsInRoot() }
                .pageBackground(spec) {
                    val peak = headerBackdropAlpha
                    verticalMask(
                        size.height - fadeHeight.toPx(), size.height,
                        0f to peak,
                        0.30f to peak * 0.78f,
                        0.70f to peak * 0.22f,
                        1f to 0f,
                    )
                }
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                .padding(bottom = fadeHeight),
        ) {
            if (expanded && canSwitchPlatformInHeader && activePlatform != null) {
                ExpandedHomeHeader(
                    layout, spec, clampedCollapse, platformOptions, activePlatform,
                    onSelect = { platformMenuOpen = false; onSelectSource(it) },
                    anchor = anchor, onOpenLocal = onOpenLocal, onExpand = { platformMenuOpen = !platformMenuOpen },
                    homeAccount = homeAccount,
                    onTitle = { onTitleClick?.invoke() },
                )
            } else Row(
                modifier = Modifier
                    .fillMaxWidth().then(innerFrame)
                    .padding(horizontal = if (narrow) 12.dp else 18.dp)
                    .then(if (compact) Modifier.heightIn(min = 48.dp) else Modifier.padding(top = 10.dp, bottom = 4.dp)),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                if (chrome) {
                    val titleFrame = (if (inlineContent == null) Modifier.weight(1f) else Modifier)
                        .padding(start = 2.dp, end = 6.dp)
                    val titleSize = when {
                        compact -> 20f
                        isHomeCollapsible -> 33f - 12f * clampedCollapse
                        else -> 32f
                    }
                    Text(
                        text = pageTitle,
                        modifier = if (onTitleClick == null) titleFrame else titleFrame.clickable(
                            interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onTitleClick,
                        ),
                        color = spec.foregroundInk,
                        fontSize = minOf(titleSize, 36f / LocalDensity.current.fontScale).sp,
                        letterSpacing = (-0.70).sp,
                        overflow = TextOverflow.Ellipsis,
                        fontWeight = FontWeight.ExtraBold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }

                if (inlineContent != null) {
                    Box(Modifier.weight(1f).padding(end = if (chrome) 10.dp else 0.dp)) { inlineContent() }
                }
                if (chrome) HeaderActions {
                    if (canSwitchPlatformInHeader && activePlatform != null) {
                        HeaderPlatformGlassPill(
                            modifier = anchor,
                            option = activePlatform,
                            expanded = platformMenuOpen,
                            compact = narrow || (compact && LocalPane.current.pageWidth < 600.dp),
                            isLight = isLight,
                            spec = spec,
                            onClick = { platformMenuOpen = !platformMenuOpen },
                        )
                    }

                    if (!isHomeCollapsible) LiquidGlassOrbButton(
                        size = 40.dp,
                        isLight = isLight,
                        modifier = Modifier
                            .semantics { contentDescription = "切换深浅主题" }
                            .onGloballyPositioned { coords ->
                                val pos = coords.positionInRoot()
                                onThemeButtonPositioned(
                                    Offset(
                                        pos.x + coords.size.width / 2f,
                                        pos.y + coords.size.height / 2f,
                                    ),
                                )
                            },
                        onClick = {
                            platformMenuOpen = false
                            onToggleTheme()
                        },
                    ) {
                        CodaIcon(
                            kind = if (isDarkTheme) CodaIconKind.ThemeLight else CodaIconKind.ThemeDark,
                            tint = spec.foregroundInk,
                            size = 20.dp,
                        )
                    }
                    if (activeTab == "plugins") {
                        if (onOpenSettings != null) LiquidGlassOrbButton(
                            size = 40.dp, isLight = isLight,
                            modifier = Modifier.semantics { contentDescription = "设置与关于" },
                            onClick = onOpenSettings,
                        ) {
                            CodaIcon(CodaIconKind.Settings, tint = spec.foregroundInk, size = 21.dp)
                        }
                    } else if (isHomeCollapsible) HomeAvatar(spec, homeAccount)
                    else HomeMenuButton(spec) {
                        platformMenuOpen = false
                        onOpenDrawer()
                    }
                }
            }
        }

        // 吸顶平台切换浮层：严格复用与播放胶囊同一套 iosLiquidGlass 光学体系。
        AnimatedVisibility(
            visible = platformMenuOpen && canSwitchPlatformInHeader,
            enter = fadeIn(tween(170)) + scaleIn(
                initialScale = 0.92f,
                transformOrigin = TransformOrigin(if (alignRight) 1f else 0f, 0f),
                animationSpec = spring(dampingRatio = 0.82f, stiffness = 460f),
            ),
            exit = fadeOut(tween(140)) + scaleOut(
                targetScale = 0.94f,
                transformOrigin = TransformOrigin(if (alignRight) 1f else 0f, 0f),
                animationSpec = tween(140),
            ),
            // 同窗口取景，直接以实际按钮在当前安全分栏内的物理边界定位，兼容横滚标签、侧栏与折叠屏。
            modifier = Modifier.layout { measurable, constraints ->
                val edge = 8.dp.roundToPx().coerceAtMost(constraints.maxWidth / 2)
                val child = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth - edge * 2))
                layout(constraints.maxWidth, child.height) {
                    val x = if (alignRight) anchorBounds.right - child.width else anchorBounds.left
                    val left = (x - headerBounds.left).roundToInt().coerceIn(edge, constraints.maxWidth - edge - child.width)
                    val top = (anchorBounds.bottom - headerBounds.bottom).roundToInt() + 5.dp.roundToPx()
                    child.place(left, top)
                }
            },
        ) {
            HeaderPlatformPopover(
                options = platformOptions,
                selectedSourceId = selectedSourceId,
                isLight = isLight,
                spec = spec,
                onManage = onOpenPlatformManager?.let { manage -> { platformMenuOpen = false; manage() } },
                onSelect = { id ->
                    platformMenuOpen = false
                    if (id != selectedSourceId) onSelectSource?.invoke(id)
                },
            )
        }
    }
}

@Composable
private fun HeaderActions(content: @Composable RowScope.() -> Unit) {
    // 控件覆盖在顶栏底纹上，不能穿过遮罩再次采样滚动的歌名。
    CompositionLocalProvider(LocalKyantBackdrop provides null, LocalLiquidGlassBackdrop provides null) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            content = content,
        )
    }
}

@Composable
private fun HeaderPlatformGlassPill(
    option: HeaderPlatformOption,
    expanded: Boolean,
    compact: Boolean,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val chevronRotation by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = spring(dampingRatio = Spring.DampingRatioNoBouncy, stiffness = 480f),
        label = "headerSourceChevron",
    )
    Row(
        modifier = modifier
            .height(44.dp)
            .iosTactileClickable(pressedScale = 0.96f, onClick = onClick)
            .compactGlass(isLight)
            .semantics { contentDescription = "切换音乐平台：${option.label}" }
            .padding(horizontal = if (compact) 10.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (option.id == "aggregate" && compact) {
            CodaIcon(kind = CodaIconKind.AllPlatforms, tint = spec.foregroundInk, size = 15.dp)
        } else if (option.id != "aggregate") {
            PlatformLogoIcon(
                sourceId = option.id,
                name = option.label,
                size = 16.dp,
                radius = 4.dp,
                iconUrl = option.iconUrl,
                brandColorHex = option.brandColor,
                glyph = option.glyph,
            )
        }
        if (!compact) {
            Text(
                text = option.label,
                color = spec.foregroundInk,
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = (-0.1).sp,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.widthIn(max = 76.dp),
            )
        }
        CodaSfIcon(
            glyph = CodaSfGlyph.ChevronDown,
            tint = spec.mutedInk,
            size = 11.dp,
            modifier = Modifier.graphicsLayer { rotationZ = chevronRotation },
        )
    }
}

@Composable
private fun HeaderPlatformPopover(
    options: List<HeaderPlatformOption>,
    selectedSourceId: String,
    isLight: Boolean,
    spec: LiquidGlassSpec,
    onManage: (() -> Unit)?,
    onSelect: (String) -> Unit,
) {
    val activeHighlight = if (isLight) Color(0x0E141518) else Color(0x16FFFFFF)
    Column(
        modifier = Modifier
            .widthIn(min = 196.dp, max = 236.dp)
            .iosLiquidGlass(
                cornerRadius = 22.dp,
                tintAlpha = if (isLight) 0.72f else 0.60f,
                elevation = if (isLight) 14.dp else 16.dp,
                isLight = isLight,
            )
            .verticalScroll(rememberScrollState())
            .padding(vertical = 8.dp, horizontal = 8.dp),
    ) {
        Text(
            text = "音乐平台",
            color = spec.mutedInk,
            fontSize = 11.5.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.2.sp,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
        )
        options.forEachIndexed { idx, option ->
            val selected = option.id == selectedSourceId
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 42.dp)
                    .clip(IosSquircleShape(14.dp))
                    .background(if (selected) activeHighlight else Color.Transparent)
                    .clickable(role = Role.RadioButton) { onSelect(option.id) }
                    .padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Box(modifier = Modifier.size(20.dp), contentAlignment = Alignment.Center) {
                    if (option.id == "aggregate") {
                        CodaIcon(
                            kind = CodaIconKind.AllPlatforms,
                            tint = if (selected) spec.foregroundInk else spec.secondaryInk,
                            size = 17.dp,
                        )
                    } else {
                        PlatformLogoIcon(
                            sourceId = option.id,
                            name = option.label,
                            size = 19.dp,
                            radius = 5.dp,
                            iconUrl = option.iconUrl,
                            brandColorHex = option.brandColor,
                            glyph = option.glyph,
                        )
                    }
                }
                Text(
                    text = option.label,
                    color = if (selected) spec.foregroundInk else spec.secondaryInk,
                    fontSize = 14.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (selected) {
                    Box(
                        modifier = Modifier
                            .size(7.dp)
                            .clip(CircleShape)
                            .background(spec.platformAccent),
                    )
                }
            }
            if (idx + 1 < options.size) {
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 10.dp),
                    thickness = 0.5.dp,
                    color = spec.dividerColor,
                )
            }
        }
        if (onManage != null) {
            HorizontalDivider(color = spec.dividerColor)
            Text("音乐平台与账号", Modifier.fillMaxWidth().clickable(onClick = onManage).padding(12.dp),
                color = spec.platformAccent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
internal fun HomeMenuButton(spec: LiquidGlassSpec, open: () -> Unit) {
    val motion = LocalMotion.current
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val pressAlpha by animateFloatAsState(
        targetValue = if (pressed) 0.46f else 1f,
        animationSpec = tween(durationMillis = if (motion) 90 else 0),
        label = "homeMenuBareAlpha",
    )
    Box(
        modifier = Modifier
            .size(44.dp)
            .semantics { contentDescription = "打开目录" }
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = open,
            )
            .graphicsLayer { alpha = pressAlpha },
        contentAlignment = Alignment.Center,
    ) {
        CodaSfIcon(CodaSfGlyph.Menu, spec.foregroundInk, 24.dp)
    }
}

// 平台列表已按用户优先级排序。首个启用的平台未登录时，不借用其他平台的头像。
internal fun homeAvatarAccount(accounts: List<PlatformAccountModel>) =
    accounts.firstOrNull { it.enabled }?.takeIf { it.loggedIn && it.sessionError.isNullOrBlank() && !it.avatarUrl.isNullOrBlank() }

@Composable
internal fun HomeAvatar(spec: LiquidGlassSpec, account: PlatformAccountModel?) {
    Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) {
        key(account?.sourceId, account?.accountId) {
            val avatar = rememberCachedArtwork(account?.avatarUrl, "header-avatar-${account?.sourceId}", 48)
            if (avatar != null) {
                Image(avatar, "主音源头像", Modifier.size(34.dp).clip(CircleShape), contentScale = ContentScale.Crop)
            } else {
                Box(Modifier.size(34.dp).semantics { contentDescription = "默认头像" }, contentAlignment = Alignment.Center) {
                    CodaIcon(CodaIconKind.Platforms, tint = spec.indexMuted, size = 24.dp)
                }
            }
        }
    }
}
