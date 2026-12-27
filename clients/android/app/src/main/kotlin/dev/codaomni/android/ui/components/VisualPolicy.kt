// 仅控制视觉装饰与进度采样，不改变后台媒体会话生命周期。
package dev.codaomni.android.ui.components

import android.app.ActivityManager
import androidx.compose.ui.platform.LocalView
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.PowerManager
import dev.codaomni.android.ui.screens.displayPrefs
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

internal val LocalRenderEffects = compositionLocalOf { true }
internal val LocalMotion = compositionLocalOf { true }
internal val LocalForeground = compositionLocalOf { true }
internal val LocalGlassSpec = compositionLocalOf { LiquidGlassSpec.Dark }

@Composable
internal fun rememberVisualPolicy(): Pair<Boolean, Boolean> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val context = LocalContext.current
    val view = LocalView.current
    val lowRam = remember(context) { context.getSystemService(ActivityManager::class.java).isLowRamDevice }
    val power = remember(context) { context.getSystemService(PowerManager::class.java) }
    fun visible() = lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) && power.isInteractive
    var foreground by remember { mutableStateOf(visible()) }
    var eco by remember { mutableStateOf(power.isPowerSaveMode) }
    DisposableEffect(lifecycle, context) {
        val observer = LifecycleEventObserver { _, _ -> foreground = visible() }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                foreground = visible()
                eco = power.isPowerSaveMode
            }
        }
        val filter = IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED).apply {
            addAction(Intent.ACTION_SCREEN_ON)
            addAction(Intent.ACTION_SCREEN_OFF)
        }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            context.unregisterReceiver(receiver)
        }
    }
    return foreground to (eco || lowRam || !view.isHardwareAccelerated)
}

@Composable
internal fun KeepPlayerAwake(view: android.view.View) {
    val keepOn = LocalForeground.current && LocalMotion.current &&
        view.context.displayPrefs().getBoolean("keep_on", true)
    DisposableEffect(view, keepOn) {
        val previous = view.keepScreenOn
        view.keepScreenOn = keepOn
        onDispose { view.keepScreenOn = previous }
    }
}
