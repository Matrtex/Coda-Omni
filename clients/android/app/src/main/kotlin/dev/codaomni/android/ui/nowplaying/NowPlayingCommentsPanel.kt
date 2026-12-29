// Android 正在播放页评论面板：顶部独立收起按钮仅关闭评论不退出播放大屏、同心圆角热门/最新排序、听友头像与随笔输入栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.layout.safeDrawingPadding
import dev.codaomni.android.LocalPane
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.CommentState
import dev.codaomni.android.ui.components.rememberCachedArtwork
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.MusicFormatters
import kotlinx.coroutines.launch

/** 全屏沉浸式歌曲评论浮层（严禁半屏）：顶部抓手条/下拉/按钮仅关闭评论并返回播放大屏，绝不退出播放页。 */
@Composable
internal fun FullScreenCommentsOverlay(
    visible: Boolean,
    songTitle: String,
    songArtist: String,
    artwork: ImageBitmap?,
    fluidColors: FluidColors,
    songKey: String,
    comments: CommentState,
    onMore: () -> Unit,
    onSwitchSort: (String) -> Unit,
    onSubmitNote: (String) -> Unit,
    onClose: () -> Unit,
) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val config = LocalConfiguration.current
    val dragY = remember { Animatable(0f) }
    val dismissPx = with(density) { 120.dp.toPx() }
    val dismissTargetPx = with(density) { (config.screenHeightDp.dp + 120.dp).toPx() }

    LaunchedEffect(visible) {
        if (visible) dragY.snapTo(0f)
    }

    AnimatedVisibility(
        visible = visible,
        enter = slideInVertically(
            animationSpec = spring(dampingRatio = 0.84f, stiffness = 340f),
            initialOffsetY = { it / 3 },
        ) + fadeIn(tween(200)),
        exit = slideOutVertically(
            animationSpec = tween(220),
            targetOffsetY = { it / 3 },
        ) + fadeOut(tween(170)),
    ) {
        val offsetPx = dragY.value
        val scale = 1f - (offsetPx / 1800f).coerceIn(0f, 0.06f)
        val corner = (offsetPx / 12f).coerceIn(0f, 30f).dp
        val dragModifier = Modifier.pointerInput(dismissPx) {
            detectVerticalDragGestures(
                onVerticalDrag = { change, dy ->
                    val next = (dragY.value + dy).coerceAtLeast(0f)
                    if (next > 0f || dy > 0f) {
                        change.consume()
                        scope.launch { dragY.snapTo(next) }
                    }
                },
                onDragEnd = {
                    scope.launch {
                        if (dragY.value >= dismissPx) {
                            dragY.animateTo(dismissTargetPx, tween(185))
                            onClose()
                        } else {
                            dragY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f))
                        }
                    }
                },
                onDragCancel = {
                    scope.launch { dragY.animateTo(0f, spring(dampingRatio = 0.78f, stiffness = 420f)) }
                },
            )
        }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    translationY = offsetPx
                    scaleX = scale
                    scaleY = scale
                }
                .clip(IosSquircleShape(corner))
                .background(panel.pageCanvas)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                ),
        ) {
            NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors)
            Box(modifier = Modifier.fillMaxSize().background(panel.pageCanvas.copy(alpha = if (panel.isLight) 0.78f else 0.62f)))

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .safeDrawingPadding()
                    .padding(horizontal = 16.dp)
                    .padding(vertical = if (LocalPane.current.short) 0.dp else 6.dp),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .then(dragModifier)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = onClose,
                        )
                        .padding(vertical = 8.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .width(42.dp)
                            .height(5.dp)
                            .clip(IosSquircleShape(99.dp))
                            .background(panel.activeAccent.copy(alpha = 0.42f)),
                    )
                }

                NowPlayingCommentsPanel(
                    songTitle = songTitle,
                    songArtist = songArtist,
                    artwork = artwork,
                    comments = comments,
                    songKey = songKey,
                    onMore = onMore,
                    onSwitchSort = onSwitchSort,
                    onSubmitNote = onSubmitNote,
                    onClose = onClose,
                )
            }
        }
    }
}

@Composable
internal fun ColumnScope.NowPlayingCommentsPanel(
    songTitle: String,
    songArtist: String = "",
    artwork: ImageBitmap? = null,
    songKey: String,
    comments: CommentState,
    onMore: () -> Unit,
    onSwitchSort: (String) -> Unit,
    onSubmitNote: (String) -> Unit,
    onClose: () -> Unit,
) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    var draftNote by remember(songKey) { mutableStateOf("") }
    key(songKey, comments.sort) {
        LazyColumn(modifier = Modifier.weight(1f).fillMaxWidth()) {
            item(key = "header") {
                CommentHeader(songTitle, songArtist, artwork, comments, onSwitchSort, onClose)
            }
            if (comments.notes.isNotEmpty()) {
                item { Text("本机随笔", color = panel.foregroundInk, modifier = Modifier.padding(top = 12.dp)) }
                itemsIndexed(comments.notes) { _, note -> CommentRowItem(note) }
            }
            if (comments.supported && comments.source != null) {
                item {
                    Text(
                        listOfNotNull("来源 · ${comments.source}", comments.total?.let { "共 $it 条" }).joinToString("  "),
                        color = panel.secondaryInk,
                        fontSize = 13.sp, modifier = Modifier.padding(vertical = 10.dp),
                    )
                }
            }
            itemsIndexed(comments.items) { _, comment ->
                CommentRowItem(comment)
                HorizontalDivider(color = panel.activeAccent.copy(alpha = 0.10f), thickness = 0.7.dp)
            }
            item {
                Box(Modifier.fillMaxWidth().padding(vertical = 12.dp), contentAlignment = Alignment.Center) {
                    when {
                        comments.loading && comments.items.isEmpty() ->
                            dev.codaomni.android.ui.components.TrackListSkeleton(count = 4, isLight = panel.isLight)
                        comments.loading -> dev.codaomni.android.ui.components.LoadingTail(panel)
                        comments.failed || comments.more -> Text(
                            if (comments.failed) "加载失败，点击重试" else "加载更多",
                            modifier = Modifier.clickable(onClick = onMore).padding(12.dp), color = panel.foregroundInk,
                        )
                        !comments.supported -> Text("当前来源不支持评论", color = panel.foregroundInk)
                        comments.items.isEmpty() -> Text("当前曲目暂无公开听友评论", color = panel.foregroundInk)
                    }
                }
            }
            if (comments.more && !comments.failed && !comments.loading) {
                item(key = "comment-tail") {
                    LaunchedEffect(comments.offset, comments.sort) { onMore() }
                }
            }
        }
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .imePadding()
            .padding(top = 8.dp)
            .iosLiquidGlass(
                cornerRadius = 20.dp,
                tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(panel.isLight),
                elevation = 8.dp,
                isLight = panel.isLight,
                blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(panel.isLight),
            )
            .padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (draftNote.isEmpty()) {
                Text(
                    text = "写下此刻听歌随笔…",
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    color = panel.secondaryInk,
                    fontSize = 13.sp,
                )
            }
            BasicTextField(
                value = draftNote,
                onValueChange = { draftNote = it },
                singleLine = true,
                textStyle = TextStyle(color = panel.activeAccent, fontSize = 13.sp),
                cursorBrush = SolidColor(panel.activeAccent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(
                    onSend = {
                        if (draftNote.isNotBlank()) {
                            onSubmitNote(draftNote)
                            draftNote = ""
                        }
                    },
                ),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        Box(
            modifier = Modifier
                .size(30.dp)
                .clip(CircleShape)
                .background(if (draftNote.isNotBlank()) panel.activeAccent else panel.activeAccent.copy(alpha = 0.14f))
                .clickable(enabled = draftNote.isNotBlank()) {
                    onSubmitNote(draftNote)
                    draftNote = ""
                },
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.SendUp,
                tint = if (draftNote.isNotBlank()) panel.primaryCtaFg else panel.activeAccent.copy(alpha = 0.45f),
                size = 15.dp,
                contentDescription = "发送随笔",
            )
        }
    }
}

@Composable
private fun CommentHeader(
    songTitle: String,
    songArtist: String,
    artwork: ImageBitmap?,
    comments: CommentState,
    onSwitchSort: (String) -> Unit,
    onClose: () -> Unit,
) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    val totalBadge = comments.total?.let(MusicFormatters::formatCommentCountCompact).orEmpty()

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 6.dp, bottom = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(IosSquircleShape(10.dp))
                    .background(panel.activeAccent.copy(alpha = 0.12f)),
                contentAlignment = Alignment.Center,
            ) {
                if (artwork != null) {
                    Image(
                        bitmap = artwork,
                        contentDescription = songTitle,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.MusicNote,
                        tint = panel.secondaryInk,
                        size = 18.dp,
                    )
                }
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Text(
                        text = "歌曲评论",
                        color = panel.activeAccent,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                    if (totalBadge.isNotEmpty() && LocalDensity.current.fontScale <= 1.3f) {
                        Box(
                            modifier = Modifier
                                .clip(IosSquircleShape(99.dp))
                                .background(panel.activeAccent.copy(alpha = 0.16f))
                                .padding(horizontal = 8.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = totalBadge,
                                color = panel.activeAccent.copy(alpha = 0.90f),
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
                if (songTitle.isNotBlank()) {
                    Text(
                        text = if (songArtist.isNotBlank()) "$songTitle · $songArtist" else songTitle,
                        color = panel.secondaryInk,
                        fontSize = 12.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Box(
                modifier = Modifier
                    .size(30.dp)
                    .clip(CircleShape)
                    .background(panel.activeAccent.copy(alpha = 0.14f))
                    .clickable(onClick = onClose),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronDown,
                    tint = panel.activeAccent.copy(alpha = 0.90f),
                    size = 15.dp,
                    contentDescription = "收起评论",
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "听友评论",
                color = panel.secondaryInk,
                fontSize = 12.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Spacer(modifier = Modifier.width(10.dp))
            // 同心连续圆角排序分段胶囊：外层 16dp + 内边距 3dp + 内层激活丸 13dp
            val outerShape = IosSquircleShape(16.dp)
            Row(
                modifier = Modifier
                    .clip(outerShape)
                    .background(panel.activeAccent.copy(alpha = 0.10f))
                    .border(0.75.dp, panel.activeAccent.copy(alpha = 0.15f), outerShape)
                    .padding(3.dp),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                listOf("hot" to "热门", "latest" to "最新").forEach { (id, label) ->
                    val selected = comments.sort == id
                    Box(
                        modifier = Modifier
                            .clip(IosSquircleShape(13.dp))
                            .background(if (selected) panel.activeAccent.copy(alpha = 0.22f) else Color.Transparent)
                            .clickable { onSwitchSort(id) }
                            .padding(horizontal = 11.dp, vertical = 4.dp),
                    ) {
                        Text(
                            text = label,
                            color = if (selected) panel.activeAccent else panel.secondaryInk,
                            fontSize = 11.5.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }
    }

    HorizontalDivider(color = panel.activeAccent.copy(alpha = 0.12f), thickness = 0.7.dp)
}

@Composable
private fun CommentRowItem(comment: CommentItemModel) {
    val panel = dev.codaomni.android.ui.components.LocalGlassSpec.current
    val avatarBmp = rememberCachedArtwork(comment.avatarUrl, "cmt-${comment.id}", 40)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            modifier = Modifier
                .size(34.dp)
                .clip(CircleShape)
                .background(panel.activeAccent.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            if (avatarBmp != null) {
                Image(
                    bitmap = avatarBmp,
                    contentDescription = comment.nickname,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Text(
                    text = comment.nickname.take(1).uppercase().ifEmpty { "乐" },
                    color = panel.activeAccent.copy(alpha = 0.90f),
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = comment.nickname,
                    color = panel.activeAccent.copy(alpha = 0.92f),
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text("${comment.likedCount}", color = panel.secondaryInk, fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ThumbUp,
                        tint = panel.secondaryInk,
                        size = 12.5.dp,
                    )
                }
            }
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = comment.content,
                color = panel.activeAccent.copy(alpha = 0.90f),
                fontSize = 13.5.sp,
                lineHeight = 20.sp,
            )
            if (comment.timeLabel.isNotBlank()) {
                Spacer(modifier = Modifier.height(5.dp))
                Text(
                    text = comment.timeLabel,
                    color = panel.secondaryInk,
                    fontSize = 11.sp,
                )
            }
        }
    }
}
