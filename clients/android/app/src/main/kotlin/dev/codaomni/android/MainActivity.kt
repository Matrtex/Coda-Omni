// Android 原生客户端主 Activity 外壳：全面屏安全区适配、端上 7 平台开箱即用、主题与喜欢持久化、全局队列抽屉与沉浸播放舞台。

package dev.codaomni.android

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.lifecycleScope
import dev.codaomni.android.playback.PlayedAudioCache
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val pendingExternalAudio = mutableStateOf<Uri?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // 旧版 Android 默认在导航栏上加遮罩，图标明暗由应用主题同步控制。
        val transparent = android.graphics.Color.TRANSPARENT
        enableEdgeToEdge(navigationBarStyle = SystemBarStyle.auto(transparent, transparent))
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        ArtworkCache.initialize(cacheDir)
        PlayedAudioCache.initialize(this)
        if (savedInstanceState == null) captureAudioIntent(intent)
        setContent {
            ActivityWindow(this) {
                val store = remember { AndroidLocalStore(this) }
                var dark by remember { mutableStateOf(store.loadDarkTheme(true)) }
                CodaTheme(isLight = !dark) {
                    CodaOmniAndroidApp(
                        store,
                        dark,
                        { nextDark ->
                            if (dark != nextDark) {
                                dark = nextDark
                                lifecycleScope.launch(Dispatchers.IO) { store.saveDarkTheme(nextDark) }
                            }
                        },
                        pendingExternalAudio.value,
                    ) {
                        pendingExternalAudio.value = null
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        captureAudioIntent(intent)
    }

    private fun captureAudioIntent(intent: Intent?) {
        if (intent?.action == Intent.ACTION_VIEW && intent.data?.scheme in listOf("file", "content")) {
            pendingExternalAudio.value = intent.data
        }
    }
}
