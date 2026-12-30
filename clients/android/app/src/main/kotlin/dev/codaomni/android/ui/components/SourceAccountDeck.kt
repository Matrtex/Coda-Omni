// Android 现有账号区真实叠卡组件：主音源置顶、点前卡或露边展开、标题收起，完整保留登录/管理/切换与拖拽排序。
package dev.codaomni.android.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import dev.codaomni.shared.PackageProgress
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlatformPreferences
import dev.codaomni.shared.PluginRepoEntryModel
import kotlin.math.roundToInt

@Composable
internal fun SourceAccountDeck(
    sources: List<InstalledSource>,
    expanded: Boolean,
    onExpandedChange: (Boolean) -> Unit,
    list: LazyListState,
    preferences: PlatformPreferences,
    spec: LiquidGlassSpec,
    messages: Map<String, String>,
    progress: PackageProgress?,
    busyId: String?,
    onMove: (String, Int) -> Unit,
    onToggle: (PlatformAccountModel) -> Unit,
    onDownload: (PluginRepoEntryModel) -> Unit,
    loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
    onSync: (PlatformAccountModel) -> Unit,
    onLogout: (PlatformAccountModel) -> Unit,
    onUninstall: (String, String) -> Unit,
) {
    val (ordered, primaryIdx) = remember(sources) { orderDeckSourcesPrimaryFirst(sources) }
    if (ordered.isEmpty()) return

    val motion = LocalMotion.current
    val density = LocalDensity.current
    val fontScale = density.fontScale
    val cardHeightDp = (DECK_CARD_HEIGHT_DP * fontScale.coerceIn(1f, 1.45f)).dp
    val cardGapDp = DECK_CARD_GAP_DP.dp
    val cardHeightPx = with(density) { cardHeightDp.toPx() }
    val cardGapPx = with(density) { cardGapDp.toPx() }
    val stridePx = cardHeightPx + cardGapPx

    val multiCard = ordered.size > 1
    val effectiveExpanded = !multiCard || expanded
    val animator = remember { SourceDeckAnimator() }

    LaunchedEffect(effectiveExpanded, ordered.size, cardHeightPx, cardGapPx, motion) {
        animator.syncGeometry(
            targetExpanded = effectiveExpanded,
            count = ordered.size,
            cardHeightPx = cardHeightPx,
            cardGapPx = cardGapPx,
            animate = motion,
            reducedMotion = !motion,
        )
        if (!animator.active) return@LaunchedEffect
        var lastNanos = withFrameNanos { it }
        while (animator.active) {
            val now = withFrameNanos { it }
            val dt = ((now - lastNanos) / 1_000_000_000.0).toFloat()
            lastNanos = now
            if (!animator.tick(dt)) break
        }
    }

    val idle = busyId == null
    val accountIds = remember(ordered) { ordered.mapNotNull { it.account?.sourceId } }
    val drag = remember(accountIds, idle, cardHeightPx, cardGapPx) {
        SourceDrag(IntArray(accountIds.size) { stridePx.roundToInt() })
    }
    val commitMove by rememberUpdatedState(onMove)
    val haptic = LocalHapticFeedback.current
    val edgePx = with(density) { 42.dp.toPx() }

    fun shiftDrag(delta: Float) {
        if (drag.move(delta)) haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
    }

    LaunchedEffect(drag, drag.from, edgePx) {
        if (drag.from < 0) return@LaunchedEffect
        var last = withFrameNanos { it }
        while (drag.from >= 0) {
            val now = withFrameNanos { it }
            if (drag.from < 0) break
            val layout = list.layoutInfo
            val origin = layout.visibleItemsInfo.firstOrNull { it.key == "installed" }?.offset ?: break
            val speed = drag.scrollSpeed(-origin, layout.viewportSize.height - layout.afterContentPadding - origin, edgePx)
            if (speed != 0f) shiftDrag(list.scrollBy(speed * edgePx * 10f * minOf((now - last) / 1e9f, 0.04f)))
            last = now
        }
    }

    val rev = animator.frameRevision
    val currentStagePx = remember(rev, ordered.size, effectiveExpanded, cardHeightPx, cardGapPx) {
        val fallback = if (!effectiveExpanded && multiCard) {
            stackedDeckHeightPx(ordered.size, cardHeightPx)
        } else {
            expandedDeckHeightPx(ordered.size, cardHeightPx, cardGapPx)
        }
        (if (animator.stageHeight.value > 1f) animator.stageHeight.value else fallback).roundToInt()
    }

    Box(modifier = Modifier.fillMaxWidth()) {
        Layout(
            content = {
                ordered.forEachIndexed { index, source ->
                    val account = source.account
                    val sourceId = account?.sourceId
                    val isPrimary = index == primaryIdx
                    val isDragged = effectiveExpanded && index == drag.from
                    key(sourceId, source.id) {
                        var landing by remember { mutableStateOf(Animatable(0f)) }
                        LaunchedEffect(landing) {
                            if (landing.value != 0f) landing.animateTo(0f, spring(0.92f, 580f))
                        }
                        val shiftY = key(drag) {
                            animateFloatAsState(
                                targetValue = if (effectiveExpanded) drag.displacement(index) else 0f,
                                animationSpec = spring(0.88f, 540f),
                                label = "deckReorderShift",
                            )
                        }

                        var manage by remember { mutableStateOf(false) }
                        var signingIn by remember { mutableStateOf(false) }
                        var choosing by remember { mutableStateOf(false) }
                        var confirmLogout by remember { mutableStateOf(false) }
                        var confirmRemoval by remember { mutableStateOf(false) }

                        val canLogin = canLoginAccount(account)
                        val update = source.entry?.takeIf { it.updateAvailable }
                        val brandHex = account?.brandColor?.takeIf { it.isNotBlank() } ?: source.entry?.brandColor
                        val brand = remember(brandHex, spec.isLight) { resolveGenericBrandColor(brandHex, spec.isLight) }

                        fun openManage() {
                            choosing = false
                            manage = true
                        }

                        val zOrder = when {
                            isDragged -> ordered.size + 4f
                            else -> (ordered.size - index).toFloat()
                        }

                        val outerCardModifier = if (!effectiveExpanded) {
                            if (index == 0) {
                                Modifier.iosTactileClickable(
                                    pressedScale = 0.985f,
                                    role = Role.Button,
                                    onClickLabel = "展开已安装音源，共 ${ordered.size} 个",
                                    onClick = { onExpandedChange(true) },
                                )
                            } else {
                                Modifier.clearAndSetSemantics {}
                            }
                        } else {
                            Modifier
                        }
                        val bodyClickModifier = if (effectiveExpanded) {
                            Modifier.iosTactileClickable(
                                pressedScale = 0.99f,
                                onClickLabel = if (canLogin) "登录${source.name}" else "管理${source.name}",
                                onLongClickLabel = "管理${source.name}",
                                onLongClick = ::openManage,
                            ) {
                                if (canLogin && idle) signingIn = true else openManage()
                            }
                        } else {
                            Modifier
                        }

                        SourceDeckCardFace(
                            source = source,
                            primary = isPrimary,
                            spec = spec,
                            contentAlphaProvider = {
                                val tick = animator.frameRevision
                                val c = if (tick >= 0) animator.cardAt(index) else null
                                when {
                                    c != null -> c.contentOpacity.value
                                    !effectiveExpanded && index > 0 -> 0f
                                    else -> 1f
                                }
                            },
                            modifier = Modifier
                                .height(cardHeightDp)
                                .zIndex(zOrder)
                                .graphicsLayer {
                                    val tick = animator.frameRevision
                                    val c = if (tick >= 0) animator.cardAt(index) else null
                                    val g = if (!effectiveExpanded && multiCard) {
                                        stackedDeckSlotGeometry(index, cardHeightPx, cardGapPx)
                                    } else {
                                        null
                                    }
                                    val animY = c?.y?.value ?: g?.translateY ?: 0f
                                    val animScale = c?.scale?.value ?: g?.scale ?: 1f
                                    val animAlpha = (c?.opacity?.value ?: g?.opacity ?: 1f).coerceIn(0f, 1f)
                                    val dragY = if (isDragged) drag.offset else shiftY.value + landing.value
                                    transformOrigin = TransformOrigin(0.5f, 0f)
                                    translationY = animY + dragY
                                    scaleX = if (isDragged) animScale * 1.015f else animScale
                                    scaleY = if (isDragged) animScale * 1.015f else animScale
                                    alpha = animAlpha
                                }
                                .then(outerCardModifier),
                            bodyModifier = bodyClickModifier,
                        ) {
                            if (!effectiveExpanded) {
                                if (index == 0) {
                                    val hintTint = if (spec.isLight) spec.indexMuted else Color.White.copy(alpha = 0.82f)
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    ) {
                                        Text(
                                            text = "展开",
                                            color = hintTint,
                                            fontSize = 11.5.sp,
                                        )
                                        CodaSfIcon(
                                            glyph = CodaSfGlyph.ChevronDown,
                                            tint = hintTint,
                                            size = 11.dp,
                                        )
                                    }
                                }
                            } else {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(2.dp),
                                ) {
                                    if (update != null && !canLogin) {
                                        PackageAction(update, true, spec, progress, busyId, onDownload)
                                    } else if (canLogin) {
                                        Box(
                                            modifier = Modifier
                                                .size(48.dp)
                                                .iosTactileClickable(onClick = ::openManage)
                                                .semantics { contentDescription = "管理${source.name}" },
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Text("•••", color = spec.indexMuted, fontSize = 12.sp)
                                        }
                                    } else if (account?.loggedIn == true && account.enabled && account.sessionError.isNullOrBlank()) {
                                        SourceDeckLoggedBadge(brand = brand, isLight = spec.isLight)
                                    }

                                    if (sourceId != null && accountIds.size > 1 && idle) {
                                        val handleMod = Modifier
                                            .semantics {
                                                contentDescription = "拖动排序，${source.name}"
                                                customActions = buildList {
                                                    if (index > 0) {
                                                        add(CustomAccessibilityAction("向前一位") {
                                                            commitMove(sourceId, mapDeckTargetToSourceIndex(sources, ordered, sourceId, index - 1))
                                                            true
                                                        })
                                                    }
                                                    if (index < accountIds.lastIndex) {
                                                        add(CustomAccessibilityAction("向后一位") {
                                                            commitMove(sourceId, mapDeckTargetToSourceIndex(sources, ordered, sourceId, index + 1))
                                                            true
                                                        })
                                                    }
                                                }
                                            }
                                            .pointerInput(drag, sourceId) {
                                                detectVerticalDragGestures(
                                                    onDragStart = {
                                                        drag.begin(index)
                                                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                                    },
                                                    onVerticalDrag = { change, dy ->
                                                        change.consume()
                                                        shiftDrag(dy)
                                                    },
                                                    onDragEnd = {
                                                        landing = Animatable(drag.releaseOffset())
                                                        drag.finish()?.let { targetIdx ->
                                                            commitMove(sourceId, mapDeckTargetToSourceIndex(sources, ordered, sourceId, targetIdx))
                                                        }
                                                    },
                                                    onDragCancel = {
                                                        landing = Animatable(drag.offset)
                                                        drag.finish()
                                                    },
                                                )
                                            }
                                        Box(
                                            modifier = handleMod.size(48.dp),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            CodaSfIcon(
                                                glyph = CodaSfGlyph.DragHandle,
                                                tint = if (isDragged) spec.platformAccent else spec.mutedInk,
                                                size = 19.dp,
                                            )
                                        }
                                    }
                                }
                            }
                        }

                        InstalledSourceManageSheets(
                            source = source,
                            index = index,
                            primary = isPrimary,
                            preferences = preferences,
                            spec = spec,
                            message = messages[sourceId],
                            progress = progress,
                            busyId = busyId,
                            manage = manage,
                            signingIn = signingIn,
                            choosing = choosing,
                            confirmLogout = confirmLogout,
                            confirmRemoval = confirmRemoval,
                            onManageChange = { manage = it },
                            onSigningInChange = { signingIn = it },
                            onChoosingChange = { choosing = it },
                            onConfirmLogoutChange = { confirmLogout = it },
                            onConfirmRemovalChange = { confirmRemoval = it },
                            move = onMove,
                            toggle = onToggle,
                            download = onDownload,
                            loginContent = loginContent,
                            sync = onSync,
                            logout = onLogout,
                            uninstall = onUninstall,
                        )
                    }
                }
            },
        ) { measurables, constraints ->
            val width = constraints.maxWidth
            val childConstraints = Constraints.fixed(width, cardHeightPx.roundToInt())
            val placeables = measurables.map { it.measure(childConstraints) }
            val stepPx = stridePx.roundToInt()
            layout(width, currentStagePx.coerceAtLeast(cardHeightPx.roundToInt())) {
                placeables.forEachIndexed { i, p ->
                    p.placeRelative(0, i * stepPx)
                }
            }
        }
        // 常态叠卡后两层露边命中带：点前卡下方露边同样可平滑展开（滑动取消不误触发）。
        if (!effectiveExpanded && multiCard) {
            val peekPx = (currentStagePx - cardHeightPx.roundToInt()).coerceAtLeast(1)
            val peekDp = with(density) { peekPx.toDp() }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .offset { IntOffset(0, cardHeightPx.roundToInt()) }
                    .height(peekDp)
                    .zIndex((ordered.size + 2).toFloat())
                    .semantics { contentDescription = "展开更多已安装音源" }
                    .iosTactileClickable(
                        pressedScale = 1f,
                        role = Role.Button,
                        onClickLabel = "展开已安装音源",
                        onClick = { onExpandedChange(true) },
                    ),
            )
        }
    }
}
