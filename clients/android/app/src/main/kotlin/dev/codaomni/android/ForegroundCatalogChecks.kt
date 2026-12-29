// 仅在应用可见且已有插件时延后检查，使用单调时钟合并后台错过的周期。
package dev.codaomni.android

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive

internal class CatalogSchedule {
    private var deadline: Long? = null

    fun waitMs(now: Long, visible: Boolean): Long? {
        if (!visible) return null
        val due = deadline ?: (now + 15_000L).also { deadline = it }
        return (due - now).coerceAtLeast(0)
    }

    fun checked(now: Long) {
        deadline = now + 30 * 60_000L
    }
}

@Composable
internal fun ForegroundCatalogChecks(
    bridge: BridgeApiClient,
    state: AppFeedState,
    installed: Boolean,
    onPluginsUpdated: suspend () -> Unit = {},
) {
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(owner, installed, bridge.baseUrl, bridge.remoteBridgeOnline) {
        if (!installed) return@LaunchedEffect
        owner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (isActive) {
                val remaining = state.checks.waitMs(SystemClock.elapsedRealtime(), visible = true) ?: break
                when {
                    remaining > 0 -> delay(remaining)
                    state.hubBusy != null -> delay(1_000)
                    else -> {
                        val model = state.loadCatalog(bridge, refresh = true)
                        state.enforceCatalogUpdates(bridge, model, onPluginsUpdated)
                    }
                }
            }
        }
    }
}
