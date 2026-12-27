// 插件官方授权专用窗口，独立临时浏览器会话只接收授权页主动发出的回调。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.safeDrawingPadding
import dev.codaomni.android.LocalPane
import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.os.Message
import android.view.View
import android.webkit.ConsoleMessage
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import dev.codaomni.shared.PluginWebAuthorization
import kotlinx.coroutines.delay
import java.util.UUID

@Composable
internal fun PluginWebAuthDialog(
    session: PluginWebAuthorization,
    onComplete: (credential: String?, error: String?) -> Unit,
) {
    val context = LocalContext.current
    val latestComplete by rememberUpdatedState(onComplete)
    val browser = remember(session) {
        AuthorizationBrowser(FrameLayout(context), session) { credential, error -> latestComplete(credential, error) }
    }
    DisposableEffect(browser) {
        onDispose { browser.dispose() }
    }
    LaunchedEffect(browser) {
        delay(PluginWebAuthorization.TIMEOUT_MS)
        browser.complete(error = "授权已超时，请重新登录")
    }
    Dialog(
        onDismissRequest = { browser.complete() },
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
            dismissOnClickOutside = false,
            securePolicy = SecureFlagPolicy.SecureOn,
        ),
    ) {
        Surface(modifier = Modifier.fillMaxSize()) {
            Column(Modifier.windowInsetsPadding(LocalPane.current.margins).safeDrawingPadding()) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(browser.address, modifier = Modifier.weight(1f))
                    TextButton(onClick = { browser.complete() }) { Text("取消授权") }
                }
                if (browser.loading) LinearProgressIndicator(Modifier.fillMaxWidth())
                AndroidView(factory = { browser.start() }, modifier = Modifier.fillMaxSize())
            }
        }
    }
}

private class AuthorizationBrowser(
    private val container: FrameLayout,
    private val session: PluginWebAuthorization,
    private val onComplete: (String?, String?) -> Unit,
) {
    var address by mutableStateOf(session.origin)
        private set
    var loading by mutableStateOf(true)
        private set
    private val profile = "coda-auth-" + UUID.randomUUID()
    private var store: ProfileStore? = null
    private var main: WebView? = null
    private var popup: WebView? = null
    private var finished = false

    fun start(): FrameLayout {
        runCatching {
            // 不支持临时配置文件时保留手动途径，避免回退到应用的共享浏览器数据。
            check(WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE))
            val profiles = ProfileStore.getInstance()
            store = profiles
            profiles.allProfileNames.filter { it.startsWith("coda-auth-") }.forEach {
                runCatching { profiles.deleteProfile(it) }
            }
            main = createPage(isPopup = false)
            main?.loadUrl(session.launchUrl)
        }.onFailure {
            complete(error = "无法建立独立授权窗口，请更新系统网页组件或使用手动方式")
        }
        return container
    }

    fun complete(credential: String? = null, error: String? = null) {
        if (finished) return
        finished = true
        session.close()
        onComplete(credential, error)
    }

    fun dispose() {
        finished = true
        session.close()
        popup?.let(::release)
        main?.let(::release)
        popup = null
        main = null
        store?.let { runCatching { it.deleteProfile(profile) } }
    }

    private fun release(view: WebView) {
        container.removeView(view)
        view.webChromeClient = null
        view.destroy()
    }

    @SuppressLint("SetJavaScriptEnabled", "RequiresFeature")
    private fun createPage(isPopup: Boolean): WebView {
        val page = WebView(container.context)
        try {
            WebViewCompat.setProfile(page, profile)
            page.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
            page.isSaveEnabled = false
            page.settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                setSupportMultipleWindows(true)
                javaScriptCanOpenWindowsAutomatically = false
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                cacheMode = WebSettings.LOAD_NO_CACHE
                setGeolocationEnabled(false)
            }
            page.webViewClient = Navigation(isPopup)
            page.webChromeClient = Windows()
            page.setDownloadListener { _, _, _, _, _ -> }
            container.addView(page)
            return page
        } catch (error: Throwable) {
            release(page)
            throw error
        }
    }

    private inner class Navigation(private val isPopup: Boolean) : WebViewClient() {
        private fun permitted(url: String): Boolean {
            if (isPopup && url == "about:blank") return true
            val origin = PluginWebAuthorization.originOf(url) ?: return false
            return isPopup || origin == session.origin
        }

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (finished) return true
            val url = request.url.toString()
            if (!request.isForMainFrame) return !request.url.scheme.equals("https", true)
            if (view === main && !request.isRedirect && url.startsWith("codaomni-auth:")) {
                when (val result = session.finish(view.url, url)) {
                    is PluginWebAuthorization.Result.Authorized -> complete(credential = result.credential)
                    PluginWebAuthorization.Result.Cancelled -> complete()
                    PluginWebAuthorization.Result.Invalid -> complete(error = "授权结果无效，请重新登录")
                }
                return true
            }
            return !permitted(url)
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            // 表单 POST 不经过常规导航回调，也要在请求发出前限制顶层页面。
            if (request.isForMainFrame && !permitted(request.url.toString())) {
                return WebResourceResponse("text/plain", "UTF-8", null)
            }
            return null
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            if (!permitted(url)) {
                view.stopLoading()
                complete(error = "授权页跳转到不受支持的地址，已停止登录")
                return
            }
            if (view === (popup ?: main)) {
                address = PluginWebAuthorization.originOf(url) ?: "正在连接授权服务…"
                loading = true
            }
        }

        override fun onPageFinished(view: WebView, url: String) {
            if (view === (popup ?: main)) loading = false
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (request.isForMainFrame) complete(error = "授权页面加载失败，请检查网络后重试")
        }

        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, errorResponse: WebResourceResponse) {
            if (request.isForMainFrame) complete(error = "授权服务暂时无法使用，请稍后再试")
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            complete(error = "系统网页组件已退出，请重新登录")
            return true
        }
    }

    private inner class Windows : WebChromeClient() {
        override fun onConsoleMessage(consoleMessage: ConsoleMessage): Boolean = true

        override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: Message): Boolean {
            if (finished || !isUserGesture || view !== main || popup != null ||
                PluginWebAuthorization.originOf(view.url) != session.origin
            ) return false
            val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false
            return runCatching {
                val child = createPage(isPopup = true)
                popup = child
                address = "正在连接授权服务…"
                loading = true
                transport.webView = child
                resultMsg.sendToTarget()
                true
            }.getOrElse {
                complete(error = "无法打开验证窗口，请重新登录")
                false
            }
        }

        override fun onCloseWindow(window: WebView) {
            if (window === popup) {
                popup = null
                address = session.origin
                loading = false
                release(window)
            } else if (window === main) {
                complete()
            }
        }
    }
}
