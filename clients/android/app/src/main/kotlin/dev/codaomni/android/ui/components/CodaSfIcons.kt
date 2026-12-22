// Android 全端统一 Apple SF Symbols 风格圆润实心矢量图标库（24×24 网格，零 Material 尖角线条，与 Windows/Apple 1:1 对齐）。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.min

enum class CodaSfGlyph {
    Play,
    Pause,
    Backward,
    Forward,
    Shuffle,
    RepeatAll,
    RepeatOne,
    Sequence,
    Timer,
    Lyrics,
    Comments,
    Queue,
    PlaylistAdd,
    More,
    Close,
    HeartFill,
    HeartOutline,
    Headphones,
    MusicNote,
    Refresh,
    Info,
    StarFill,
    StarOutline,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    AlignCenter,
    AlignLeft,
    Sliders,
    Translate,
    SendUp,
    ThumbUp,
    DragHandle,
    Person,
}

private val SF_PATH_CACHE = ConcurrentHashMap<CodaSfGlyph, Path>()

private fun sfPathsFor(glyph: CodaSfGlyph): List<String> = when (glyph) {
    // Apple Music 饱满圆角实心播放三角（play.fill）
    CodaSfGlyph.Play -> listOf(
        "M 6.8,5.1 C 6.8,3.85 8.15,3.1 9.25,3.75 L 19.65,10.55 C 20.65,11.2 20.65,12.8 19.65,13.45 L 9.25,20.25 C 8.15,20.9 6.8,20.15 6.8,18.9 Z",
    )
    // Apple Music 双圆润实心暂停柱（pause.fill）
    CodaSfGlyph.Pause -> listOf(
        "M 5.6,4.0 H 9.2 A 1.7,1.7 0 0 1 10.9,5.7 V 18.3 A 1.7,1.7 0 0 1 9.2,20.0 H 5.6 A 1.7,1.7 0 0 1 3.9,18.3 V 5.7 A 1.7,1.7 0 0 1 5.6,4.0 Z",
        "M 14.8,4.0 H 18.4 A 1.7,1.7 0 0 1 20.1,5.7 V 18.3 A 1.7,1.7 0 0 1 18.4,20.0 H 14.8 A 1.7,1.7 0 0 1 13.1,18.3 V 5.7 A 1.7,1.7 0 0 1 14.8,4.0 Z",
    )
    // Apple Music 双圆润实心左三角上一首（backward.fill，无竖杠）
    CodaSfGlyph.Backward -> listOf(
        "M 10.45,6.25 C 11.25,5.75 12.25,6.32 12.25,7.25 V 16.75 C 12.25,17.68 11.25,18.25 10.45,17.75 L 2.85,12.95 C 2.12,12.50 2.12,11.50 2.85,11.05 Z",
        "M 19.85,6.25 C 20.65,5.75 21.65,6.32 21.65,7.25 V 16.75 C 21.65,17.68 20.65,18.25 19.85,17.75 L 12.25,12.95 C 11.52,12.50 11.52,11.50 12.25,11.05 Z",
    )
    // Apple Music 双圆润实心右三角下一首（forward.fill，无竖杠）
    CodaSfGlyph.Forward -> listOf(
        "M 4.15,6.25 C 3.35,5.75 2.35,6.32 2.35,7.25 V 16.75 C 2.35,17.68 3.35,18.25 4.15,17.75 L 11.75,12.95 C 12.48,12.50 12.48,11.50 11.75,11.05 Z",
        "M 13.55,6.25 C 12.75,5.75 11.75,6.32 11.75,7.25 V 16.75 C 11.75,17.68 12.75,18.25 13.55,17.75 L 21.15,12.95 C 21.88,12.50 21.88,11.50 21.15,11.05 Z",
    )
    // 随机播放（iOS shuffle 柔和圆润双交叉箭头）
    CodaSfGlyph.Shuffle -> listOf(
        "M 4.0,6.2 H 6.6 C 7.5,6.2 8.3,6.6 8.9,7.3 L 15.3,14.8 C 15.6,15.2 16.0,15.4 16.5,15.4 H 17.0 V 13.5 C 17.0,13.0 17.6,12.7 18.0,13.1 L 21.3,16.0 C 21.7,16.3 21.7,16.9 21.3,17.2 L 18.0,20.1 C 17.6,20.5 17.0,20.2 17.0,19.7 V 17.8 H 16.3 C 15.3,17.8 14.4,17.3 13.8,16.6 L 7.4,9.1 C 7.1,8.7 6.7,8.6 6.2,8.6 H 4.0 A 1.2,1.2 0 0 1 4.0,6.2 Z",
        "M 4.0,15.4 H 6.2 C 6.7,15.4 7.1,15.2 7.4,14.8 L 9.5,12.4 L 11.1,14.2 L 8.9,16.7 C 8.3,17.4 7.5,17.8 6.6,17.8 H 4.0 A 1.2,1.2 0 0 1 4.0,15.4 Z",
        "M 13.8,7.4 C 14.4,6.7 15.3,6.2 16.3,6.2 H 17.0 V 4.3 C 17.0,3.8 17.6,3.5 18.0,3.9 L 21.3,6.8 C 21.7,7.1 21.7,7.7 21.3,8.0 L 18.0,10.9 C 17.6,11.3 17.0,11.0 17.0,10.5 V 8.6 H 16.5 C 16.0,8.6 15.6,8.8 15.3,9.2 L 13.5,11.3 L 11.9,9.5 Z",
    )
    // 列表循环（iOS repeat 饱满实心箭环）
    CodaSfGlyph.RepeatAll -> listOf(
        "M 7.2,6.0 H 16.2 V 3.9 C 16.2,3.3 16.9,3.0 17.4,3.4 L 21.1,6.6 C 21.5,6.9 21.5,7.5 21.1,7.8 L 17.4,11.0 C 16.9,11.4 16.2,11.1 16.2,10.5 V 8.4 H 7.2 C 6.2,8.4 5.4,9.2 5.4,10.2 V 11.4 A 1.2,1.2 0 0 1 3.0,11.4 V 10.2 C 3.0,7.9 4.9,6.0 7.2,6.0 Z",
        "M 16.8,18.0 H 7.8 V 20.1 C 7.8,20.7 7.1,21.0 6.6,20.6 L 2.9,17.4 C 2.5,17.1 2.5,16.5 2.9,16.2 L 6.6,13.0 C 7.1,12.6 7.8,12.9 7.8,13.5 V 15.6 H 16.8 C 17.8,15.6 18.6,14.8 18.6,13.8 V 12.6 A 1.2,1.2 0 0 1 21.0,12.6 V 13.8 C 21.0,16.1 19.1,18.0 16.8,18.0 Z",
    )
    // 单曲循环（iOS repeat.1 饱满箭环 + 居中 1）
    CodaSfGlyph.RepeatOne -> listOf(
        "M 7.2,6.0 H 16.2 V 3.9 C 16.2,3.3 16.9,3.0 17.4,3.4 L 21.1,6.6 C 21.5,6.9 21.5,7.5 21.1,7.8 L 17.4,11.0 C 16.9,11.4 16.2,11.1 16.2,10.5 V 8.4 H 7.2 C 6.2,8.4 5.4,9.2 5.4,10.2 V 11.4 A 1.2,1.2 0 0 1 3.0,11.4 V 10.2 C 3.0,7.9 4.9,6.0 7.2,6.0 Z",
        "M 16.8,18.0 H 7.8 V 20.1 C 7.8,20.7 7.1,21.0 6.6,20.6 L 2.9,17.4 C 2.5,17.1 2.5,16.5 2.9,16.2 L 6.6,13.0 C 7.1,12.6 7.8,12.9 7.8,13.5 V 15.6 H 16.8 C 17.8,15.6 18.6,14.8 18.6,13.8 V 12.6 A 1.2,1.2 0 0 1 21.0,12.6 V 13.8 C 21.0,16.1 19.1,18.0 16.8,18.0 Z",
        "M 11.6,9.5 H 13.0 V 14.5 H 11.3 V 11.2 L 10.5,11.7 L 9.8,10.6 Z",
    )
    // 顺序播放（实心三横条 + 顺行右三角）
    CodaSfGlyph.Sequence -> listOf(
        "M 4.0,5.6 H 19.6 A 1.25,1.25 0 0 1 19.6,8.1 H 4.0 A 1.25,1.25 0 0 1 4.0,5.6 Z",
        "M 4.0,10.8 H 14.6 A 1.25,1.25 0 0 1 14.6,13.3 H 4.0 A 1.25,1.25 0 0 1 4.0,10.8 Z",
        "M 4.0,16.0 H 12.6 A 1.25,1.25 0 0 1 12.6,18.5 H 4.0 A 1.25,1.25 0 0 1 4.0,16.0 Z",
        "M 16.6,13.6 L 21.2,16.7 C 21.7,17.0 21.7,17.7 21.2,18.0 L 16.6,21.0 C 16.0,21.4 15.2,21.0 15.2,20.3 V 14.3 C 15.2,13.6 16.0,13.2 16.6,13.6 Z",
    )
    // 睡眠定时（iOS timer 圆润实心秒表）
    CodaSfGlyph.Timer -> listOf(
        "M 9.6,2.4 H 14.4 A 1.0,1.0 0 0 1 14.4,4.4 H 9.6 A 1.0,1.0 0 0 1 9.6,2.4 Z",
        "M 12.0,5.5 A 7.6,7.6 0 1 0 12.0,20.7 A 7.6,7.6 0 1 0 12.0,5.5 Z M 12.0,8.1 A 1.05,1.05 0 0 1 13.05,9.15 V 12.6 L 15.4,14.0 A 1.05,1.05 0 1 1 14.3,15.8 L 11.45,14.1 C 11.15,13.9 10.95,13.55 10.95,13.15 V 9.15 A 1.05,1.05 0 0 1 12.0,8.1 Z",
    )
    // 歌词气泡（iOS quote.bubble.fill）
    CodaSfGlyph.Lyrics -> listOf(
        "M 6.0,4.6 H 18.0 A 2.8,2.8 0 0 1 20.8,7.4 V 14.8 A 2.8,2.8 0 0 1 18.0,17.6 H 10.8 L 6.4,20.6 C 5.9,20.9 5.3,20.6 5.3,20.0 V 17.6 C 4.0,17.3 3.2,16.2 3.2,14.8 V 7.4 A 2.8,2.8 0 0 1 6.0,4.6 Z M 8.1,8.9 H 15.9 A 0.9,0.9 0 0 1 15.9,10.7 H 8.1 A 0.9,0.9 0 0 1 8.1,8.9 Z M 8.1,12.1 H 12.9 A 0.9,0.9 0 0 1 12.9,13.9 H 8.1 A 0.9,0.9 0 0 1 8.1,12.1 Z",
    )
    // 歌曲评论（iOS ellipsis.bubble.fill 纯实心圆角气泡 + 三圆点镂空）
    CodaSfGlyph.Comments -> listOf(
        "M 6.0,4.4 H 18.0 A 2.8,2.8 0 0 1 20.8,7.2 V 14.8 A 2.8,2.8 0 0 1 18.0,17.6 H 10.6 L 6.3,20.6 C 5.8,20.9 5.2,20.6 5.2,20.0 V 17.6 C 3.9,17.3 3.2,16.2 3.2,14.8 V 7.2 A 2.8,2.8 0 0 1 6.0,4.4 Z M 8.2,9.8 A 1.25,1.25 0 1 0 8.2,12.3 A 1.25,1.25 0 1 0 8.2,9.8 Z M 12.0,9.8 A 1.25,1.25 0 1 0 12.0,12.3 A 1.25,1.25 0 1 0 12.0,9.8 Z M 15.8,9.8 A 1.25,1.25 0 1 0 15.8,12.3 A 1.25,1.25 0 1 0 15.8,9.8 Z",
    )
    // 播放列表（iOS list.bullet 圆润实心圆点 + 胶囊横条）
    CodaSfGlyph.Queue -> listOf(
        "M 4.4,5.4 A 1.5,1.5 0 1 0 4.4,8.4 A 1.5,1.5 0 1 0 4.4,5.4 Z",
        "M 8.6,5.7 H 19.8 A 1.2,1.2 0 0 1 19.8,8.1 H 8.6 A 1.2,1.2 0 0 1 8.6,5.7 Z",
        "M 4.4,10.5 A 1.5,1.5 0 1 0 4.4,13.5 A 1.5,1.5 0 1 0 4.4,10.5 Z",
        "M 8.6,10.8 H 19.8 A 1.2,1.2 0 0 1 19.8,13.2 H 8.6 A 1.2,1.2 0 0 1 8.6,10.8 Z",
        "M 4.4,15.6 A 1.5,1.5 0 1 0 4.4,18.6 A 1.5,1.5 0 1 0 4.4,15.6 Z",
        "M 8.6,15.9 H 16.4 A 1.2,1.2 0 0 1 16.4,18.3 H 8.6 A 1.2,1.2 0 0 1 8.6,15.9 Z",
    )
    // 下一首插队（iOS text.badge.plus 圆润横条 + 右下实心加号）
    CodaSfGlyph.PlaylistAdd -> listOf(
        "M 4.0,5.6 H 18.8 A 1.15,1.15 0 0 1 18.8,7.9 H 4.0 A 1.15,1.15 0 0 1 4.0,5.6 Z",
        "M 4.0,10.5 H 14.0 A 1.15,1.15 0 0 1 14.0,12.8 H 4.0 A 1.15,1.15 0 0 1 4.0,10.5 Z",
        "M 4.0,15.4 H 11.4 A 1.15,1.15 0 0 1 11.4,17.7 H 4.0 A 1.15,1.15 0 0 1 4.0,15.4 Z",
        "M 17.5,12.2 A 1.1,1.1 0 0 1 18.6,13.3 V 19.7 A 1.1,1.1 0 0 1 16.4,19.7 V 13.3 A 1.1,1.1 0 0 1 17.5,12.2 Z",
        "M 13.2,16.5 A 1.1,1.1 0 0 1 14.3,15.4 H 20.7 A 1.1,1.1 0 0 1 20.7,17.6 H 14.3 A 1.1,1.1 0 0 1 13.2,16.5 Z",
    )
    // 更多三圆点（iOS ellipsis）
    CodaSfGlyph.More -> listOf(
        "M 5.6,10.1 A 1.9,1.9 0 1 0 5.6,13.9 A 1.9,1.9 0 1 0 5.6,10.1 Z",
        "M 12.0,10.1 A 1.9,1.9 0 1 0 12.0,13.9 A 1.9,1.9 0 1 0 12.0,10.1 Z",
        "M 18.4,10.1 A 1.9,1.9 0 1 0 18.4,13.9 A 1.9,1.9 0 1 0 18.4,10.1 Z",
    )
    // 关闭交叉（iOS xmark 圆头实心）
    CodaSfGlyph.Close -> listOf(
        "M 6.9,5.1 L 18.9,17.1 A 1.28,1.28 0 0 1 17.1,18.9 L 5.1,6.9 A 1.28,1.28 0 0 1 6.9,5.1 Z",
        "M 17.1,5.1 L 5.1,17.1 A 1.28,1.28 0 0 0 6.9,18.9 L 18.9,6.9 A 1.28,1.28 0 0 0 17.1,5.1 Z",
    )
    // 喜欢实心（iOS heart.fill）
    CodaSfGlyph.HeartFill -> listOf(
        "M 12,20.3 C 12,20.3 3.8,15.1 3.8,9.3 C 3.8,6.2 6.2,4.0 9.0,4.0 C 10.7,4.0 12,5.1 12,5.1 C 12,5.1 13.3,4.0 15.0,4.0 C 17.8,4.0 20.2,6.2 20.2,9.3 C 20.2,15.1 12,20.3 12,20.3 Z",
    )
    // 喜欢镂空（iOS heart 圆润轮廓）
    CodaSfGlyph.HeartOutline -> listOf(
        "M 12,20.3 C 12,20.3 3.8,15.1 3.8,9.3 C 3.8,6.2 6.2,4.0 9.0,4.0 C 10.7,4.0 12,5.1 12,5.1 C 12,5.1 13.3,4.0 15.0,4.0 C 17.8,4.0 20.2,6.2 20.2,9.3 C 20.2,15.1 12,20.3 12,20.3 Z M 12,17.7 C 14.5,15.9 18.0,12.6 18.0,9.3 C 18.0,7.4 16.7,6.1 15.0,6.1 C 13.7,6.1 12.7,7.0 12.0,7.9 C 11.3,7.0 10.3,6.1 9.0,6.1 C 7.3,6.1 6.0,7.4 6.0,9.3 C 6.0,12.6 9.5,15.9 12,17.7 Z",
    )
    // 音频输出耳机（iOS headphones 饱满实心耳罩）
    CodaSfGlyph.Headphones -> listOf(
        "M 12.0,3.8 C 7.2,3.8 3.4,7.6 3.4,12.4 V 16.2 C 3.4,18.2 4.9,19.8 6.8,19.8 H 7.6 C 8.4,19.8 9.0,19.2 9.0,18.4 V 13.6 C 9.0,12.8 8.4,12.2 7.6,12.2 H 5.6 C 5.8,8.7 8.6,6.0 12.0,6.0 C 15.4,6.0 18.2,8.7 18.4,12.2 H 16.4 C 15.6,12.2 15.0,12.8 15.0,13.6 V 18.4 C 15.0,19.2 15.6,19.8 16.4,19.8 H 17.2 C 19.1,19.8 20.6,18.2 20.6,16.2 V 12.4 C 20.6,7.6 16.8,3.8 12.0,3.8 Z",
    )
    // 双音符占位（iOS music.note）
    CodaSfGlyph.MusicNote -> listOf(
        "M 17.6,4.2 L 9.8,5.8 C 9.1,6.0 8.6,6.6 8.6,7.3 V 15.4 A 2.9,2.5 0 1 0 10.8,17.8 V 10.2 L 16.4,9.0 V 13.9 A 2.9,2.5 0 1 0 18.6,16.3 V 5.4 C 18.6,4.6 18.2,4.1 17.6,4.2 Z",
    )
    // 刷新（iOS arrow.clockwise）
    CodaSfGlyph.Refresh -> listOf(
        "M 12.0,4.0 C 14.7,4.0 17.1,5.3 18.5,7.4 V 4.8 A 1.15,1.15 0 0 1 20.8,4.8 V 10.2 C 20.8,10.8 20.3,11.3 19.7,11.3 H 14.3 A 1.15,1.15 0 0 1 14.3,9.0 H 16.9 C 15.9,7.4 14.1,6.3 12.0,6.3 C 8.8,6.3 6.3,8.8 6.3,12.0 C 6.3,15.2 8.8,17.7 12.0,17.7 C 14.3,17.7 16.3,16.3 17.2,14.3 A 1.15,1.15 0 0 1 19.3,15.2 C 18.0,18.0 15.2,20.0 12.0,20.0 C 7.6,20.0 4.0,16.4 4.0,12.0 C 4.0,7.6 7.6,4.0 12.0,4.0 Z",
    )
    // 歌手简介小圆 i（iOS info）
    CodaSfGlyph.Info -> listOf(
        "M 12.0,5.2 A 1.55,1.55 0 1 0 12.0,8.3 A 1.55,1.55 0 1 0 12.0,5.2 Z",
        "M 10.6,10.4 H 12.2 C 13.0,10.4 13.4,10.9 13.4,11.6 V 17.0 H 14.6 A 1.0,1.0 0 0 1 14.6,19.0 H 9.8 A 1.0,1.0 0 0 1 9.8,17.0 H 11.0 V 12.4 H 10.6 A 1.0,1.0 0 0 1 10.6,10.4 Z",
    )
    // 实心星标（iOS star.fill）
    CodaSfGlyph.StarFill -> listOf(
        "M 12.0,3.2 L 14.65,8.58 L 20.6,9.44 L 16.3,13.62 L 17.32,19.55 L 12.0,16.75 L 6.68,19.55 L 7.7,13.62 L 3.4,9.44 L 9.35,8.58 Z",
    )
    // 镂空星标（iOS star）
    CodaSfGlyph.StarOutline -> listOf(
        "M 12.0,3.2 L 14.65,8.58 L 20.6,9.44 L 16.3,13.62 L 17.32,19.55 L 12.0,16.75 L 6.68,19.55 L 7.7,13.62 L 3.4,9.44 L 9.35,8.58 Z M 12.0,6.6 L 10.25,10.16 L 6.32,10.73 L 9.16,13.5 L 8.49,17.42 L 12.0,15.57 L 15.51,17.42 L 14.84,13.5 L 17.68,10.73 L 13.75,10.16 Z",
    )
    // 左箭头（iOS chevron.left）
    CodaSfGlyph.ChevronLeft -> listOf(
        "M 15.2,5.3 A 1.35,1.35 0 0 0 13.3,5.3 L 7.6,11.0 C 7.0,11.6 7.0,12.4 7.6,13.0 L 13.3,18.7 A 1.35,1.35 0 0 0 15.2,16.8 L 10.4,12.0 L 15.2,7.2 A 1.35,1.35 0 0 0 15.2,5.3 Z",
    )
    // 右箭头（iOS chevron.right）
    CodaSfGlyph.ChevronRight -> listOf(
        "M 8.8,5.3 A 1.35,1.35 0 0 1 10.7,5.3 L 16.4,11.0 C 17.0,11.6 17.0,12.4 16.4,13.0 L 10.7,18.7 A 1.35,1.35 0 0 1 8.8,16.8 L 13.6,12.0 L 8.8,7.2 A 1.35,1.35 0 0 1 8.8,5.3 Z",
    )
    // 下箭头（iOS chevron.down）
    CodaSfGlyph.ChevronDown -> listOf(
        "M 5.3,8.3 A 1.35,1.35 0 0 1 7.2,8.3 L 12.0,13.1 L 16.8,8.3 A 1.35,1.35 0 0 1 18.7,10.2 L 13.0,15.9 C 12.4,16.5 11.6,16.5 11.0,15.9 L 5.3,10.2 A 1.35,1.35 0 0 1 5.3,8.3 Z",
    )
    // 居中对齐（iOS text.aligncenter）
    CodaSfGlyph.AlignCenter -> listOf(
        "M 4.4,5.4 H 19.6 A 1.2,1.2 0 0 1 19.6,7.8 H 4.4 A 1.2,1.2 0 0 1 4.4,5.4 Z",
        "M 7.2,10.8 H 16.8 A 1.2,1.2 0 0 1 16.8,13.2 H 7.2 A 1.2,1.2 0 0 1 7.2,10.8 Z",
        "M 5.4,16.2 H 18.6 A 1.2,1.2 0 0 1 18.6,18.6 H 5.4 A 1.2,1.2 0 0 1 5.4,16.2 Z",
    )
    // 左对齐（iOS text.alignleft）
    CodaSfGlyph.AlignLeft -> listOf(
        "M 4.4,5.4 H 19.6 A 1.2,1.2 0 0 1 19.6,7.8 H 4.4 A 1.2,1.2 0 0 1 4.4,5.4 Z",
        "M 4.4,10.8 H 14.6 A 1.2,1.2 0 0 1 14.6,13.2 H 4.4 A 1.2,1.2 0 0 1 4.4,10.8 Z",
        "M 4.4,16.2 H 17.6 A 1.2,1.2 0 0 1 17.6,18.6 H 4.4 A 1.2,1.2 0 0 1 4.4,16.2 Z",
    )
    // 滑块调节（iOS slider.horizontal.3）
    CodaSfGlyph.Sliders -> listOf(
        "M 4.2,6.4 H 19.8 A 1.05,1.05 0 0 1 19.8,8.5 H 4.2 A 1.05,1.05 0 0 1 4.2,6.4 Z",
        "M 8.6,5.2 A 2.25,2.25 0 1 0 8.6,9.7 A 2.25,2.25 0 1 0 8.6,5.2 Z",
        "M 4.2,11.0 H 19.8 A 1.05,1.05 0 0 1 19.8,13.1 H 4.2 A 1.05,1.05 0 0 1 4.2,11.0 Z",
        "M 15.6,9.8 A 2.25,2.25 0 1 0 15.6,14.3 A 2.25,2.25 0 1 0 15.6,9.8 Z",
        "M 4.2,15.6 H 19.8 A 1.05,1.05 0 0 1 19.8,17.7 H 4.2 A 1.05,1.05 0 0 1 4.2,15.6 Z",
        "M 10.2,14.4 A 2.25,2.25 0 1 0 10.2,18.9 A 2.25,2.25 0 1 0 10.2,14.4 Z",
    )
    // 歌词译文开关（圆润清晰「文」字双语图标，适配 34dp 圆形玻璃球）
    CodaSfGlyph.Translate -> listOf(
        "M 11.0,3.8 A 1.15,1.15 0 0 1 13.3,3.8 V 6.2 H 19.6 A 1.1,1.1 0 0 1 19.6,8.4 H 17.5 C 16.7,11.1 15.3,13.5 13.6,15.3 C 15.3,16.7 17.3,17.7 19.6,18.4 A 1.15,1.15 0 0 1 18.9,20.6 C 16.2,19.8 13.9,18.5 12.0,16.8 C 10.1,18.5 7.8,19.8 5.1,20.6 A 1.15,1.15 0 0 1 4.4,18.4 C 6.7,17.7 8.7,16.7 10.4,15.3 C 8.7,13.5 7.3,11.1 6.5,8.4 H 4.4 A 1.1,1.1 0 0 1 4.4,6.2 H 11.0 Z M 8.9,8.4 C 9.6,10.5 10.7,12.3 12.0,13.7 C 13.3,12.3 14.4,10.5 15.1,8.4 Z",
    )
    // 发送上箭头（iOS arrow.up 圆润实心）
    CodaSfGlyph.SendUp -> listOf(
        "M 11.0,5.2 C 11.6,4.6 12.4,4.6 13.0,5.2 L 18.2,10.4 A 1.35,1.35 0 0 1 16.3,12.3 L 13.4,9.4 V 18.0 A 1.4,1.4 0 0 1 10.6,18.0 V 9.4 L 7.7,12.3 A 1.35,1.35 0 0 1 5.8,10.4 Z",
    )
    // 点赞大拇指（iOS hand.thumbsup.fill 圆润实心）
    CodaSfGlyph.ThumbUp -> listOf(
        "M 4.4,10.4 H 6.8 A 1.2,1.2 0 0 1 8.0,11.6 V 19.2 A 1.2,1.2 0 0 1 6.8,20.4 H 4.4 A 1.4,1.4 0 0 1 3.0,19.0 V 11.8 A 1.4,1.4 0 0 1 4.4,10.4 Z",
        "M 9.6,10.4 L 12.6,4.6 C 13.2,3.5 14.8,3.6 15.3,4.8 C 15.5,5.3 15.6,6.0 15.4,6.7 L 14.8,9.4 H 18.6 C 20.1,9.4 21.2,10.8 20.9,12.3 L 19.7,18.3 C 19.4,19.5 18.4,20.4 17.1,20.4 H 10.8 C 10.1,20.4 9.6,19.9 9.6,19.2 Z",
    )
    // 队列排序三横条手柄（iOS line.3.horizontal）
    CodaSfGlyph.DragHandle -> listOf(
        "M 4.4,6.2 H 19.6 A 1.15,1.15 0 0 1 19.6,8.5 H 4.4 A 1.15,1.15 0 0 1 4.4,6.2 Z",
        "M 4.4,10.85 H 19.6 A 1.15,1.15 0 0 1 19.6,13.15 H 4.4 A 1.15,1.15 0 0 1 4.4,10.85 Z",
        "M 4.4,15.5 H 19.6 A 1.15,1.15 0 0 1 19.6,17.8 H 4.4 A 1.15,1.15 0 0 1 4.4,15.5 Z",
    )
    // 歌手默认肖像（iOS person.fill）
    CodaSfGlyph.Person -> listOf(
        "M 12,4.0 A 3.8,3.8 0 1 0 12,11.6 A 3.8,3.8 0 1 0 12,4.0 Z",
        "M 4.8,19.4 C 5.3,15.5 8.3,13.5 12,13.5 C 15.7,13.5 18.7,15.5 19.2,19.4 C 19.3,20.0 18.8,20.4 18.2,20.4 H 5.8 C 5.2,20.4 4.7,20.0 4.8,19.4 Z",
    )
}

internal fun parseCombinedSfPath(paths: List<String>): Path {
    val combined = Path().apply { fillType = PathFillType.EvenOdd }
    val parser = PathParser()
    for (d in paths) {
        parser.clear()
        parser.parsePathString(d)
        combined.addPath(parser.toPath())
    }
    return combined
}

/** Apple Music 统一圆润实心矢量图标组件（零锯齿、自动等比居中至 24×24 网格）。 */
@Composable
fun CodaSfIcon(
    glyph: CodaSfGlyph,
    tint: Color,
    size: Dp = 20.dp,
    contentDescription: String? = null,
    modifier: Modifier = Modifier,
) {
    val cachedPath = remember(glyph) {
        SF_PATH_CACHE.getOrPut(glyph) { parseCombinedSfPath(sfPathsFor(glyph)) }
    }
    val semanticsMod = if (!contentDescription.isNullOrBlank()) {
        Modifier.semantics { this.contentDescription = contentDescription }
    } else {
        Modifier
    }
    Canvas(modifier = modifier.then(semanticsMod).size(size)) {
        val s = min(this.size.width, this.size.height) / 24f
        val ox = (this.size.width - 24f * s) * 0.5f
        val oy = (this.size.height - 24f * s) * 0.5f
        withTransform({
            translate(ox, oy)
            scale(s, s, Offset.Zero)
        }) {
            drawPath(path = cachedPath, color = tint)
        }
    }
}
