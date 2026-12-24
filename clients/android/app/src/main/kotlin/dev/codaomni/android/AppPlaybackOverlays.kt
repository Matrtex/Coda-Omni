// Android 全局悬浮播放舞台与队列抽屉宿主：从 MainActivity 解耦覆盖层逻辑以保持主壳精简。

package dev.codaomni.android

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import dev.codaomni.android.playback.PlaybackCoordinator
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.PlayQueueSheet
import dev.codaomni.android.ui.nowplaying.NowPlayingScreen
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.SongModel

@Composable
internal fun AppPlaybackOverlays(
    playback: PlaybackCoordinator,
    localStore: AndroidLocalStore,
    likedTracks: MutableList<SongModel>,
    queueSheetOpen: Boolean,
    nowPlayingOpen: Boolean,
    isLight: Boolean,
    onDismissQueue: () -> Unit,
    onDismissNowPlaying: () -> Unit,
    onGoHome: () -> Unit,
) {
    PlayQueueSheet(
        visible = queueSheetOpen,
        queue = playback.allQueueTracks,
        currentQueueIndex = playback.currentQueueIndex,
        isPlaying = playback.isPlaying,
        loopModeLabel = playback.loopModeLabel(),
        isLight = isLight,
        onDismiss = onDismissQueue,
        onCycleLoopMode = { playback.cycleLoopMode() },
        onClearQueue = { playback.clearQueue() },
        onSelectIndex = { idx -> playback.selectQueueIndex(idx) },
        onMoveIndex = { from, to -> playback.moveQueueItem(from, to) },
        onRemoveIndex = { idx -> playback.removeFromQueue(idx) },
        onGoHome = onGoHome,
    )

    var nowPlayingSession by remember { mutableIntStateOf(0) }
    LaunchedEffect(nowPlayingOpen) {
        if (nowPlayingOpen) nowPlayingSession += 1
    }

    AnimatedVisibility(
        visible = nowPlayingOpen && playback.currentSong != null,
        enter = slideInVertically(
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 360f),
            initialOffsetY = { it / 4 },
        ) + fadeIn(tween(240)),
        exit = slideOutVertically(
            animationSpec = tween(250, easing = CubicBezierEasing(0.4f, 0f, 1f, 1f)),
            targetOffsetY = { it / 4 },
        ) + fadeOut(tween(200)),
    ) {
        key(nowPlayingSession) {
        playback.currentSong?.let { song ->
            val cursor = LyricParser.findCursor(playback.lyrics, playback.positionMs, playback.lyricOffsetMs)
            NowPlayingScreen(
                song = song,
                artwork = playback.currentArtwork,
                fluidColors = playback.fluidColors,
                isPlaying = playback.isPlaying,
                isLiked = likedTracks.any { it.songKey == song.songKey },
                loopMode = playback.loopMode,
                positionMs = playback.positionMs,
                durationMs = playback.durationMs,
                preferredQuality = playback.currentQualityId,
                qualityLabel = playback.qualityLabel,
                availableQualities = playback.availableQualities,
                qualitySourceName = playback.qualitySourceName,
                lyrics = playback.lyrics,
                cursor = cursor,
                lyricOffsetMs = playback.lyricOffsetMs,
                queue = playback.allQueueTracks,
                currentQueueIndex = playback.currentQueueIndex,
                loopModeLabel = playback.loopModeLabel(),
                comments = playback.comments,
                commentTotalCount = playback.commentTotalCount,
                commentSort = playback.commentSort,
                commentsLoading = playback.commentsLoading,
                sleepMinutesLeft = playback.sleepMinutesLeft,
                onDismiss = onDismissNowPlaying,
                onTogglePlay = { playback.togglePlayPause() },
                onToggleLike = {
                    val idx = likedTracks.indexOfFirst { it.songKey == song.songKey }
                    if (idx >= 0) {
                        likedTracks.removeAt(idx)
                        playback.showToast("已取消喜欢")
                    } else {
                        likedTracks.add(0, song)
                        playback.showToast("已加入我喜欢的音乐")
                    }
                    localStore.saveLikedSongs(likedTracks)
                },
                onCycleLoopMode = { playback.cycleLoopMode() },
                onCycleSleepTimer = { playback.cycleSleepTimer() },
                onSelectQuality = { qualityId -> playback.switchQuality(qualityId) },
                onCommentsVisibilityChanged = playback::showComments,
                onSwitchCommentSort = { sort -> playback.switchCommentSort(sort) },
                onSubmitCommentNote = { note -> playback.submitLocalCommentNote(note) },
                onAdjustLyricOffset = { playback.adjustLyricOffset(it) },
                onSelectQueueIndex = { playback.selectQueueIndex(it) },
                onMoveQueueIndex = { from, to -> playback.moveQueueItem(from, to) },
                onRemoveQueueIndex = { playback.removeFromQueue(it) },
                onClearQueue = { playback.clearQueue() },
                onPrev = { playback.playPrevious() },
                onNext = { playback.playNext(manual = true) },
                onSeek = { playback.seekTo(it) },
            )
        }
        }
    }
}
