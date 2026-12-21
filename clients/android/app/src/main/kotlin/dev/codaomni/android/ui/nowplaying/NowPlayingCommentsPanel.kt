// Android 正在播放页评论面板：展示总评论数角标、同心连续圆角热门/最新排序胶囊、真实听友头像与底部随笔输入栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.ThumbUpOffAlt
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.MusicFormatters

@Composable
internal fun ColumnScope.NowPlayingCommentsPanel(
    comments: List<CommentItemModel>,
    commentTotalCount: Long,
    commentSort: String,
    loading: Boolean,
    onSwitchSort: (String) -> Unit,
    onSubmitNote: (String) -> Unit,
) {
    var draftNote by remember { mutableStateOf("") }
    val totalBadge = MusicFormatters.formatCommentCountCompact(commentTotalCount)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = "歌曲评论",
                color = Color.White,
                fontSize = 19.sp,
                fontWeight = FontWeight.Bold,
            )
            if (totalBadge.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .clip(IosSquircleShape(99.dp))
                        .background(Color.White.copy(alpha = 0.14f))
                        .padding(horizontal = 8.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = totalBadge,
                        color = Color.White.copy(alpha = 0.88f),
                        fontSize = 11.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }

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
                    )
                }
            }
        }
    }

    if (loading) {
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
            if (comments.isEmpty()) {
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
        }
    }

    val inputShape = IosSquircleShape(20.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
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
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.Send,
                contentDescription = "发送随笔",
                tint = if (draftNote.isNotBlank()) Color(0xFF0E0F12) else Color.White.copy(alpha = 0.45f),
                modifier = Modifier.size(14.dp),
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
                    Text("${comment.likedCount}", color = Color.White.copy(alpha = 0.56f), fontSize = 11.5.sp)
                    Icon(
                        imageVector = Icons.Rounded.ThumbUpOffAlt,
                        contentDescription = null,
                        tint = Color.White.copy(alpha = 0.56f),
                        modifier = Modifier.size(13.dp),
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
