// 不可播倒计时由播放协调器独占，手动操作与播放恢复均可撤销。
package dev.codaomni.android.playback

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

internal class AutoSkip(
    private val scope: CoroutineScope,
    private val eligible: () -> Boolean,
    private val notify: (String) -> Unit,
    private val advance: () -> Unit,
    private val wait: suspend (Long) -> Unit = { delay(it) },
) {
    private var countdown: Job? = null
    private var skips = 0
    private var failed = false
    var message: String? = null
        private set

    fun cancel(reset: Boolean = true) {
        countdown?.cancel()
        countdown = null
        message = null
        failed = false
        if (reset) skips = 0
    }

    fun fail(reason: String) {
        if (failed) return
        failed = true
        if (!eligible() || skips >= 5) {
            notify(if (skips >= 5) "$reason，已连续跳过 5 首，停止自动切换" else reason)
            return
        }
        countdown = scope.launch {
            for (seconds in 4 downTo 1) {
                if (!eligible()) return@launch
                message = "$reason，${seconds} 秒后播放下一首"
                notify(requireNotNull(message))
                wait(1_000L)
            }
            if (isActive && eligible()) {
                countdown = null
                skips++
                advance()
            }
        }
    }
}
