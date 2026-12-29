// 依据当前窗口的分隔折痕选择连续可用区域，弹窗与主内容共用同一侧。
package dev.codaomni.android

import androidx.compose.foundation.layout.ime
import android.app.Activity
import android.os.Build
import android.view.RoundedCorner
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.union
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.dp
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import kotlinx.coroutines.flow.map

internal enum class WindowWidthTier {
    COMPACT_SMALL,
    STANDARD,
    FOLD_MEDIUM,
    FOLD_WIDE,
    LARGE_TABLET,
}

internal data class WindowPane(
    val width: Dp,
    val height: Dp,
    val margins: WindowInsets,
    val windowHeight: Dp = height,
) {
    // 五档宽度断点：360dp 小屏 / 392–430dp 标准机 / 600–720dp 常规折叠 / 720–840dp 阔折叠 / >= 840dp 大屏平板。
    val widthTier: WindowWidthTier get() = when {
        width < 392.dp -> WindowWidthTier.COMPACT_SMALL
        width < 600.dp -> WindowWidthTier.STANDARD
        width < 720.dp -> WindowWidthTier.FOLD_MEDIUM
        width < 840.dp -> WindowWidthTier.FOLD_WIDE
        else -> WindowWidthTier.LARGE_TABLET
    }
    val isCompactSmall get() = widthTier == WindowWidthTier.COMPACT_SMALL
    val isExpandedWidth get() = width >= 600.dp
    val isLargeTablet get() = widthTier == WindowWidthTier.LARGE_TABLET
    val short get() = height < 360.dp
    val landscape get() = width >= 480.dp && width > windowHeight
    val useRail get() = (landscape || isLargeTablet) && height >= 208.dp
    val railSpace get() = if (useRail) 80.dp else 0.dp
    val landscapePlayer get() = (landscape || isLargeTablet) && height >= 184.dp
    val splitDetail get() = landscape || isLargeTablet
    val pageWidth get() = minOf(width - railSpace, 1080.dp)
    val readableWidth get() = minOf(pageWidth, 680.dp)
    val dockMaxWidth get() = if (isExpandedWidth) 520.dp else width
    val playlistColumns get() = when {
        landscape -> ((pageWidth - 24.dp) / (if (short) 126.dp else 144.dp)).toInt().coerceIn(2, 7)
        isLargeTablet -> ((pageWidth - 36.dp) / 168.dp).toInt().coerceIn(3, 5)
        widthTier == WindowWidthTier.FOLD_WIDE -> 4
        widthTier == WindowWidthTier.FOLD_MEDIUM -> 3
        else -> 2
    }
}

internal val LocalPane = compositionLocalOf { WindowPane(360.dp, 640.dp, WindowInsets(0)) }

@Composable
internal fun hidePageHeader(): Boolean {
    val pane = LocalPane.current
    return pane.height < 160.dp || (pane.short && WindowInsets.ime.getBottom(LocalDensity.current) > 0)
}

// 分别枚举两轴的连续区间，避免先选较大半侧后错过三折屏的最宽区域。
internal fun contiguousPane(
    width: Int,
    height: Int,
    hinges: List<IntRect>,
    visible: IntRect = IntRect(0, 0, width, height),
): IntRect {
    fun longest(length: Int, low: Int, high: Int, cuts: List<Pair<Int, Int>>): Pair<Int, Int> {
        var start = 0
        var best = 0 to 0
        var bestVisible = -1
        for ((near, far) in cuts.sortedBy { it.first } + (length to length)) {
            if (near !in 0..length || far !in near..length) continue
            val usable = (minOf(near, high) - maxOf(start, low)).coerceAtLeast(0)
            if (near > start && usable > bestVisible) {
                best = start to near
                bestVisible = usable
            }
            start = maxOf(start, far)
        }
        return if (best.second > best.first) best else 0 to length
    }
    val vertical = hinges.filter { it.top <= 0 && it.bottom >= height }.map { it.left to it.right }
    val horizontal = hinges.filter { it.left <= 0 && it.right >= width }.map { it.top to it.bottom }
    val (left, right) = longest(width, visible.left, visible.right, vertical)
    val (top, bottom) = longest(height, visible.top, visible.bottom, horizontal)
    return IntRect(left, top, right, bottom)
}

@Composable
internal fun ActivityWindow(activity: Activity, content: @Composable () -> Unit) {
    val features = remember(activity) {
        WindowInfoTracker.getOrCreate(activity).windowLayoutInfo(activity).map { info ->
            info.displayFeatures.filterIsInstance<FoldingFeature>().filter {
                it.isSeparating || it.occlusionType == FoldingFeature.OcclusionType.FULL
            }.map { feature -> feature.bounds.run { IntRect(left, top, right, bottom) } }
        }
    }
    val hinges by features.collectAsState(emptyList())
    // 圆角内接矩形的边距为半径的 1 - 1/√2，和打孔、状态栏取并集，不重复累加。
    val config = LocalConfiguration.current
    val view = LocalView.current
    val safe = WindowInsets.safeDrawing.union(WindowInsets.displayCutout)
    val density = LocalDensity.current
    val corners = if (Build.VERSION.SDK_INT >= 31 && config.screenWidthDp > config.screenHeightDp) {
        val insets = view.rootWindowInsets
        fun radius(position: Int) = insets?.getRoundedCorner(position)?.radius ?: 0
        val top = maxOf(radius(RoundedCorner.POSITION_TOP_LEFT), radius(RoundedCorner.POSITION_TOP_RIGHT))
        val bottom = maxOf(radius(RoundedCorner.POSITION_BOTTOM_LEFT), radius(RoundedCorner.POSITION_BOTTOM_RIGHT))
        WindowInsets(
            top = (top * 0.30f).toInt().takeIf { it > safe.getTop(density) } ?: 0,
            bottom = (bottom * 0.30f).toInt().takeIf { it > safe.getBottom(density) } ?: 0,
        )
    } else WindowInsets(0)
    WindowContent(hinges, safe.union(corners), corners, content)
}

@Composable
internal fun WindowContent(
    hinges: List<IntRect>,
    safe: WindowInsets = WindowInsets.safeDrawing,
    corners: WindowInsets = WindowInsets(0),
    content: @Composable () -> Unit,
) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = constraints.maxWidth
        val h = constraints.maxHeight
        val density = LocalDensity.current
        val direction = LocalLayoutDirection.current
        val visible = IntRect(
            safe.getLeft(density, direction), safe.getTop(density),
            w - safe.getRight(density, direction), h - safe.getBottom(density),
        )
        val rect = remember(w, h, hinges, visible) { contiguousPane(w, h, hinges, visible) }
        val margins = remember(rect, w, h, corners) {
            WindowInsets(rect.left, rect.top, w - rect.right, h - rect.bottom).union(corners)
        }
        val width = minOf(rect.right, visible.right) - maxOf(rect.left, visible.left)
        val height = minOf(rect.bottom, visible.bottom) - maxOf(rect.top, visible.top)
        // 键盘只压缩内容高度，避免输入中因宽高比变化重建搜索框。
        val imeOpen = WindowInsets.ime.getBottom(density) > 0
        val pane = with(density) {
            val usableHeight = height.coerceAtLeast(0).toDp()
            WindowPane(width.coerceAtLeast(0).toDp(), usableHeight, margins, if (imeOpen) rect.height.toDp() else usableHeight)
        }
        CompositionLocalProvider(LocalPane provides pane) {
            Box(Modifier.fillMaxSize().windowInsetsPadding(margins).clipToBounds()) { content() }
        }
    }
}
