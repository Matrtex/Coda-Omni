// Android 单曲请求调度，先提交播放再加载附属数据，切歌时一起取消旧任务。

package dev.codaomni.android.playback

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal class TrackRequests(
    private val scope: CoroutineScope,
    private val wait: suspend (Long) -> Unit = { delay(it) },
) {
    private var track: Job? = null
    private var comments: Job? = null
    private var resolving = false
    private var commentsVisible = false
    private var commentsLoaded = false
    private var readComments: (suspend () -> Boolean)? = null

    fun start(
        local: Boolean,
        submit: suspend () -> Boolean,
        onResolved: () -> Unit,
        artwork: suspend () -> Unit,
        qualities: suspend () -> Unit,
        lyrics: suspend () -> Unit,
        loadComments: suspend () -> Boolean,
    ) {
        val skipping = resolving && !local
        cancel()
        resolving = true
        track = scope.launch {
            // 正常选曲直接解析。仅在上一个解析还没完成时合并连续点击。
            if (skipping) wait(80L)
            launch { artwork() }
            val submitted = try {
                submit()
            } finally {
                if (isActive) {
                    resolving = false
                    onResolved()
                }
            }
            if (!isActive || !submitted) return@launch

            // 单插件共用串行沙盒。给连续切歌留一个短窗口，避免为路过的歌曲排队。
            if (!local) wait(150L)
            readComments = loadComments
            requestComments()
            if (!local) launch { qualities() }
            launch { lyrics() }
        }
    }

    fun showComments(visible: Boolean) {
        commentsVisible = visible
        if (visible) requestComments() else comments?.cancel()
    }

    fun moreComments() {
        if (comments?.isActive == true) return
        commentsLoaded = false
        requestComments()
    }

    fun changeCommentSort() {
        comments?.cancel()
        commentsLoaded = false
        requestComments()
    }

    private fun requestComments() {
        val load = readComments ?: return
        if (!commentsVisible || commentsLoaded || comments?.isActive == true) return
        comments = scope.launch {
            val loaded = load()
            if (isActive) commentsLoaded = loaded
        }
    }

    fun cancel() {
        track?.cancel()
        comments?.cancel()
        resolving = false
        readComments = null
        commentsLoaded = false
    }
}
