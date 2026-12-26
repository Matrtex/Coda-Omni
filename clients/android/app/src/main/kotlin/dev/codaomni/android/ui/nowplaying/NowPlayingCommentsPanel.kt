// Android 正在播放页评论面板：顶部独立收起按钮仅关闭评论不退出播放大屏、同心圆角热门/最新排序、听友头像与随笔输入栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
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
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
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
    comments: List<CommentItemModel>,
    commentTotalCount: Long,
    commentSort: String,
    loading: Boolean,
    onSwitchSort: (String) -> Unit,
    onSubmitNote: (String) -> Unit,
    onClose: () -> Unit,
) {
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
                .background(Color(0xFF0E1017))
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                ),
        ) {
            NowPlayingBackdrop(artwork = artwork, fluidColors = fluidColors)
            Box(modifier = Modifier.fillMaxSize().background(Color(0xA80B0C12)))

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .statusBarsPadding()
                    .navigationBarsPadding()
                    .padding(horizontal = 20.dp)
                    .padding(top = 6.dp, bottom = 14.dp),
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
                            .background(Color.White.copy(alpha = 0.42f)),
                    )
                }

                NowPlayingCommentsPanel(
                    songTitle = songTitle,
                    songArtist = songArtist,
                    artwork = artwork,
                    comments = comments,
                    commentTotalCount = commentTotalCount,
                    commentSort = commentSort,
                    loading = loading,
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
    comments: List<CommentItemModel>,
    commentTotalCount: Long,
    commentSort: String,
    loading: Boolean,
    onSwitchSort: (String) -> Unit,
    onSubmitNote: (String) -> Unit,
    onClose: () -> Unit,
) {
    var draftNote by remember { mutableStateOf("") }
    val totalBadge = MusicFormatters.formatCommentCountCompact(commentTotalCount)

    // 全屏评论双行响应式头部：第一行歌曲封面 + 标题/评论数单行徽章 + 收起按钮，第二行统计 + 同心圆角排序胶囊，彻底杜绝窄屏或大字号折行
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .pointerInput(Unit) {
                var totalDy = 0f
                detectVerticalDragGestures(
                    onDragStart = { totalDy = 0f },
                    onVerticalDrag = { _, dy -> if (dy > 0) totalDy += dy },
                    onDragEnd = { if (totalDy > 90f) onClose() },
                )
            }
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
                    .background(Color.White.copy(alpha = 0.12f)),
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
                        tint = Color.White.copy(alpha = 0.56f),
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
                        color = Color.White,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                    if (totalBadge.isNotEmpty()) {
                        Box(
                            modifier = Modifier
                                .clip(IosSquircleShape(99.dp))
                                .background(Color.White.copy(alpha = 0.16f))
                                .padding(horizontal = 8.dp, vertical = 2.dp),
                        ) {
                            Text(
                                text = totalBadge,
                                color = Color.White.copy(alpha = 0.90f),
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
                        color = Color.White.copy(alpha = 0.62f),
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
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable(onClick = onClose),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronDown,
                    tint = Color.White.copy(alpha = 0.90f),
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
                text = if (totalBadge.isNotEmpty()) "共 $totalBadge 条听友评论" else "听友热评与随笔",
                color = Color.White.copy(alpha = 0.54f),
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
                    .background(Color.White.copy(alpha = 0.10f))
                    .border(0.75.dp, Color.White.copy(alpha = 0.15f), outerShape)
                    .padding(3.dp),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                listOf("hot" to "热门", "latest" to "最新").forEach { (id, label) ->
                    val selected = commentSort == id
                    Box(
                        modifier = Modifier
                            .clip(IosSquircleShape(13.dp))
                            .background(if (selected) Color.White.copy(alpha = 0.22f) else Color.Transparent)
                            .clickable { onSwitchSort(id) }
                            .padding(horizontal = 11.dp, vertical = 4.dp),
                    ) {
                        Text(
                            text = label,
                            color = if (selected) Color.White else Color.White.copy(alpha = 0.62f),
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

    HorizontalDivider(color = Color.White.copy(alpha = 0.12f), thickness = 0.7.dp)

    val playback = dev.codaomni.android.LocalActions.current?.nav?.playback
    if (loading && comments.isEmpty()) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center,
        ) {
            CircularProgressIndicator(
                color = Color.White,
                strokeWidth = 2.dp,
                modifier = Modifier.size(24.dp),
            )
        }
    } else {
        LazyColumn(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            if (comments.isEmpty() && playback?.commentError == null) {
                item {
                    Text(
                        text = "当前曲目暂无公开听友评论。",
                        color = Color.White.copy(alpha = 0.60f),
                        modifier = Modifier.padding(top = 36.dp),
                    )
                }
            } else {
                itemsIndexed(comments, key = { idx, c -> "${c.id}-$idx" }) { _, c ->
                    CommentRowItem(comment = c)
                    HorizontalDivider(color = Color.White.copy(alpha = 0.10f), thickness = 0.7.dp)
                }
            }
            if (playback != null && (playback.commentOffset != null || playback.commentError != null)) {
                item(key = "comment-tail") {
                    val message = playback.commentError
                    if (message != null) {
                        androidx.compose.material3.TextButton(onClick = playback::moreComments) { Text(message, color = Color.White) }
                    } else {
                        LaunchedEffect(playback.commentOffset, commentSort, loading) {
                            if (!loading && playback.commentOffset != 0) playback.moreComments()
                        }
                        CircularProgressIndicator(Modifier.size(20.dp), color = Color.White, strokeWidth = 2.dp)
                    }
                }
            }
        }
    }

    val inputShape = IosSquircleShape(20.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .imePadding()
            .padding(top = 8.dp)
            .clip(inputShape)
            .background(Color.White.copy(alpha = 0.10f))
            .border(0.75.dp, Color.White.copy(alpha = 0.16f), inputShape)
            .padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (draftNote.isEmpty()) {
                Text(
                    text = "写下此刻听歌随笔…",
                    color = Color.White.copy(alpha = 0.46f),
                    fontSize = 13.sp,
                )
            }
            BasicTextField(
                value = draftNote,
                onValueChange = { draftNote = it },
                singleLine = true,
                textStyle = TextStyle(color = Color.White, fontSize = 13.sp),
                cursorBrush = SolidColor(Color.White),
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
                .background(if (draftNote.isNotBlank()) Color.White else Color.White.copy(alpha = 0.14f))
                .clickable(enabled = draftNote.isNotBlank()) {
                    onSubmitNote(draftNote)
                    draftNote = ""
                },
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph = CodaSfGlyph.SendUp,
                tint = if (draftNote.isNotBlank()) Color(0xFF0E0F12) else Color.White.copy(alpha = 0.45f),
                size = 15.dp,
                contentDescription = "发送随笔",
            )
        }
    }
}

@Composable
private fun CommentRowItem(comment: CommentItemModel) {
    var avatarBmp by remember(comment.avatarUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(comment.avatarUrl) {
        if (!comment.avatarUrl.isNullOrBlank()) {
            avatarBmp = ArtworkCache.loadBitmapAndPalette(comment.avatarUrl, "cmt-${comment.id}").first
        }
    }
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
                .background(Color.White.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            if (avatarBmp != null) {
                Image(
                    bitmap = avatarBmp!!,
                    contentDescription = comment.nickname,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Text(
                    text = comment.nickname.take(1).uppercase().ifEmpty { "乐" },
                    color = Color.White.copy(alpha = 0.90f),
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
                    color = Color.White.copy(alpha = 0.92f),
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
                    Text("${comment.likedCount}", color = Color.White.copy(alpha = 0.56f), fontSize = 11.5.sp, maxLines = 1, softWrap = false)
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ThumbUp,
                        tint = Color.White.copy(alpha = 0.56f),
                        size = 12.5.dp,
                    )
                }
            }
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = comment.content,
                color = Color.White.copy(alpha = 0.90f),
                fontSize = 13.5.sp,
                lineHeight = 20.sp,
            )
            if (comment.timeLabel.isNotBlank()) {
                Spacer(modifier = Modifier.height(5.dp))
                Text(
                    text = comment.timeLabel,
                    color = Color.White.copy(alpha = 0.44f),
                    fontSize = 11.sp,
                )
            }
        }
    }
}
