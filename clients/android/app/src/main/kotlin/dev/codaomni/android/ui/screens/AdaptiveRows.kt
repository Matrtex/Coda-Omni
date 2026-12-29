// 横屏并排展示两项，播放、排队和分页仍使用原列表索引。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import dev.codaomni.android.LocalPane

@Composable
internal fun useTwoColumns(): Boolean {
    val pane = LocalPane.current
    val threshold = if (pane.landscape) 680.dp else 600.dp
    return pane.pageWidth >= threshold * LocalDensity.current.fontScale.coerceAtLeast(1f)
}

internal fun <T> LazyListScope.adaptiveRows(
    data: List<T>,
    twoColumns: Boolean,
    key: (Int, T) -> String,
    item: @Composable (Int, T) -> Unit,
) {
    val columns = if (twoColumns) 2 else 1
    items((data.size + columns - 1) / columns, key = { row -> key(row * columns, data[row * columns]) }) { row ->
        val index = row * columns
        if (twoColumns) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(22.dp)) {
                Box(Modifier.weight(1f)) { item(index, data[index]) }
                if (index + 1 < data.size) {
                    Box(Modifier.weight(1f)) { item(index + 1, data[index + 1]) }
                } else Spacer(Modifier.weight(1f))
            }
        } else item(index, data[index])
    }
}

@Composable
internal fun detailScrollPadding() = dev.codaomni.android.ui.components.rememberPageScrollPadding(
    extraTop = if (LocalPane.current.landscape) 4.dp else 68.dp,
)
