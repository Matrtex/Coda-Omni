// 搜索栏跟踪输入法预编辑和焦点，按提交动作启动搜索。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.platformAccent
import dev.codaomni.android.ui.components.compactGlass
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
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
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec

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
    val input = if (field.text == keyword) field else TextFieldValue(keyword, TextRange(keyword.length))
    val inputShape = IosSquircleShape(18.dp)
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
            BasicTextField(
                value = input,
                onValueChange = {
                    field = it
                    onComposing(it.composition != null)
                    if (it.text != keyword) onKeywordChange(it.text)
                },
                singleLine = true,
                textStyle = TextStyle(color = spec.foregroundInk, fontSize = 14.sp),
                cursorBrush = SolidColor(spec.foregroundInk),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSearch() }),
                modifier = Modifier.weight(1f).heightIn(min = 48.dp).onFocusChanged { onFocus(it.isFocused) },
                decorationBox = { innerTextField ->
                    Row(
                        modifier = Modifier.padding(start = 14.dp, end = 8.dp),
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
            if (keyword.isNotEmpty() || hasResults) {
                LiquidGlassOrbButton(32.dp, onClearSearch, isLight = spec.isLight, touchSize = 48.dp) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Close,
                        tint = spec.mutedInk,
                        size = 13.dp,
                        contentDescription = "清空并返回唱片墙",
                    )
                }
            } else if (showRefresh) {
                LiquidGlassOrbButton(32.dp, onRefresh, isLight = spec.isLight, touchSize = 48.dp) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Refresh,
                        contentDescription = "唱片墙换一批",
                        tint = spec.secondaryInk,
                        size = 17.dp,
                    )
                }
            }
        }
        if (keyword.isNotBlank()) {
            Box(
                modifier = Modifier
                    .heightIn(min = 48.dp)
                    .iosTactileClickable(onClick = onSearch)
                    .compactGlass(spec.isLight)
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(text = "搜索", color = spec.platformAccent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}
