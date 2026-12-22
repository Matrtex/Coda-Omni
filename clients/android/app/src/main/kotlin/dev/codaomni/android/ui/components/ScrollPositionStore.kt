// Android 跨页面与横滑货架滚动位置持久化注册表：返回详情页或切 Tab 后像素级保留纵/横向滚动位置，杜绝重刷回顶。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf

/** 全局会话级滚动位置注册表（以语义键保存 LazyRow / LazyColumn 的首项索引与像素偏移）。 */
@Stable
class ScrollPositionRegistry {
    private val offsets = HashMap<String, Pair<Int, Int>>()

    fun get(key: String): Pair<Int, Int> = offsets[key] ?: (0 to 0)

    fun save(key: String, index: Int, offset: Int) {
        offsets[key] = index to offset
    }

    /** 主动刷新（如新关键词搜索、新发现「换一批」）时重置对应前缀的滚动位置至起点。 */
    fun clearPrefix(prefix: String) {
        val it = offsets.keys.iterator()
        while (it.hasNext()) {
            if (it.next().startsWith(prefix)) it.remove()
        }
    }
}

val LocalScrollPositionRegistry = staticCompositionLocalOf<ScrollPositionRegistry?> { null }

/** 创建并自动持久化 LazyRow / LazyColumn 滚动状态；传入 null 时退化为普通 rememberLazyListState。 */
@Composable
fun rememberPersistentLazyListState(persistKey: String?): LazyListState {
    val registry = LocalScrollPositionRegistry.current
    if (persistKey.isNullOrBlank() || registry == null) {
        return rememberLazyListState()
    }
    val (savedIndex, savedOffset) = registry.get(persistKey)
    val state = rememberLazyListState(
        initialFirstVisibleItemIndex = savedIndex,
        initialFirstVisibleItemScrollOffset = savedOffset,
    )
    LaunchedEffect(state, persistKey, registry) {
        snapshotFlow { state.firstVisibleItemIndex to state.firstVisibleItemScrollOffset }
            .collect { (idx, off) -> registry.save(persistKey, idx, off) }
    }
    DisposableEffect(state, persistKey, registry) {
        onDispose {
            registry.save(persistKey, state.firstVisibleItemIndex, state.firstVisibleItemScrollOffset)
        }
    }
    return state
}
