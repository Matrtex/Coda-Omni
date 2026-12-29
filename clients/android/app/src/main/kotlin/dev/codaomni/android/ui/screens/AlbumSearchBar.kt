// 搜索栏跟踪输入法预编辑和焦点，按提交动作启动搜索；清空时销毁旧输入会话避免中文输入法回写。

package dev.codaomni.android.ui.screens

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IndexRadii
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.platformAccent

@Composable
internal fun AlbumSearchBar(
    keyword: String,
    hasResults: Boolean,
    showRefresh: Boolean,
    spec: LiquidGlassSpec,
    onKeywordChange: (String) -> Unit,
    onClearSearch: () -> Unit,
    onSearch: () -> Unit,
    onRefresh: () -> Unit,
    onFocus: (Boolean) -> Unit = {},
    onComposing: (Boolean) -> Unit = {},
) {
    var field by remember { mutableStateOf(TextFieldValue(keyword, TextRange(keyword.length))) }
    var clearSeq by remember { mutableIntStateOf(0) }
    var clearing by remember { mutableStateOf(false) }
    LaunchedEffect(keyword) {
        if (keyword.isEmpty() && field.text.isNotEmpty()) {
            field = TextFieldValue("")
        }
    }
    LaunchedEffect(clearSeq) {
        if (clearSeq > 0) {
            withFrameNanos { }
            withFrameNanos { }
            clearing = false
        }
    }
    val input = if (field.text == keyword) field else TextFieldValue(keyword, TextRange(keyword.length))
    val inputShape = IosSquircleShape(IndexRadii.MediumCard)

    fun handleClear() {
        clearing = true
        clearSeq += 1
        field = TextFieldValue("")
        onComposing(false)
        onClearSearch()
    }

    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .clip(inputShape)
                .background(spec.inputBg)
                .border(0.75.dp, spec.inputBorder, inputShape),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            key(clearSeq) {
                BasicTextField(
                    value = input,
                    onValueChange = { next ->
                        if (clearing) {
                            if (next.text.isEmpty()) field = next
                        } else {
                            field = next
                            onComposing(next.composition != null)
                            if (next.text != keyword) onKeywordChange(next.text)
                        }
                    },
                    singleLine = true,
                    textStyle = TextStyle(color = spec.foregroundInk, fontSize = 14.sp),
                    cursorBrush = SolidColor(spec.foregroundInk),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                    modifier = Modifier
                        .weight(1f)
                        .heightIn(min = 48.dp)
                        .onFocusChanged { onFocus(it.isFocused) },
                    decorationBox = { innerTextField ->
                        Row(
                            modifier = Modifier.padding(start = 14.dp, end = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            CodaIcon(kind = CodaIconKind.Search, tint = spec.mutedInk, size = 18.dp)
                            Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                                if (keyword.isEmpty()) {
                                    Text(
                                        text = "搜索歌曲、歌手或专辑…",
                                        color = spec.mutedInk,
                                        fontSize = 14.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                innerTextField()
                            }
                        }
                    },
                )
            }
            if (keyword.isNotEmpty() || hasResults) {
                SearchBarInlineIconButton(
                    description = "清空并返回唱片墙",
                    isLight = spec.isLight,
                    onClick = ::handleClear,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Close,
                        tint = spec.secondaryInk,
                        size = 14.dp,
                    )
                }
            } else if (showRefresh) {
                SearchBarInlineIconButton(
                    description = "唱片墙换一批",
                    isLight = spec.isLight,
                    onClick = onRefresh,
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Refresh,
                        tint = spec.secondaryInk,
                        size = 17.dp,
                    )
                }
            }
        }
        if (keyword.isNotBlank()) {
            val actionShape = IosSquircleShape(IndexRadii.MediumCard)
            Box(
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .iosTactileClickable(onClick = onSearch)
                    .iosLiquidGlass(
                        cornerRadius = IndexRadii.MediumCard,
                        tintAlpha = if (spec.isLight) 0.94f else 0.88f,
                        elevation = 3.dp,
                        isLight = spec.isLight,
                        compactControl = true,
                    )
                    .border(0.75.dp, spec.inputBorder, actionShape)
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = "搜索",
                    color = spec.platformAccent,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    softWrap = false,
                )
            }
        }
    }
}

/** 搜索框内无底纯图标按钮：彻底移除嵌套圆底/胶囊，保留 44dp 触控热区与按压轻缩放反馈。 */
@Composable
private fun SearchBarInlineIconButton(
    description: String,
    isLight: Boolean,
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.86f else 1f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 560f),
        label = "searchInlineScale",
    )
    val pressAlpha by animateFloatAsState(
        targetValue = if (pressed) (if (isLight) 0.08f else 0.14f) else 0f,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 520f),
        label = "searchInlineGlow",
    )
    val pressTint = if (isLight) Color(0xFF141518) else Color.White
    Box(
        modifier = Modifier
            .size(44.dp)
            .semantics { contentDescription = description }
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .drawBehind {
                if (pressAlpha > 0.002f) {
                    drawCircle(pressTint.copy(alpha = pressAlpha), radius = (size.minDimension - 10.dp.toPx()) * 0.5f)
                }
            }
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
        contentAlignment = Alignment.Center,
    ) {
        content()
    }
}
