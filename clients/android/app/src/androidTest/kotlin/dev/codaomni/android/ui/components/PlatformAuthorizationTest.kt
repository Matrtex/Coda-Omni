// 使用离线插件模型验证直接授权入口、旧版兼容路径及登录提示，不访问外部网站。

package dev.codaomni.android.ui.components

import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import dev.codaomni.shared.PlatformAccountModel
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

class PlatformAuthorizationTest {
    @get:Rule val rule = createComposeRule()

    private val plugin = PlatformAccountModel(
        sourceId = "demo", name = "演示", shortName = "演示", supported = true, loggedIn = false,
        supportsQr = false, supportsSms = false, supportsCookie = true, supportsWebLogin = true,
        webLoginUrl = "https://example.invalid/login", webLoginAuthorizeUrl = "https://login.example.invalid/authorize",
        loginButtonLabel = "继续授权", hasLibrary = true,
    )

    private fun render(initial: PlatformAccountModel, onAuthorize: () -> Unit = {}) = mutableStateOf(initial).also { account ->
        rule.setContent {
            WebOrCookieLoginTabContent(
                platform = account.value,
                isWebMode = true,
                cookieInput = "",
                onCookieChange = {},
                busy = false,
                spec = LiquidGlassSpec.of(true),
                fieldColors = OutlinedTextFieldDefaults.colors(),
                onQuickJump = { error("不应启动外部浏览器") },
                onAuthorize = onAuthorize,
                onPasteClipboard = {},
                onSubmitCookie = {},
            )
        }
    }

    @Test
    fun directLoginShowsOriginAndKeepsManualEntryCollapsed() {
        var opens = 0
        val account = render(plugin) { opens++ }
        rule.onNodeWithText("https://login.example.invalid", substring = true).assertIsDisplayed()
        rule.onNodeWithText("验证并登录").assertDoesNotExist()
        rule.onNodeWithText("继续授权").performClick()
        rule.runOnIdle { assertEquals(1, opens) }
        rule.onNodeWithText("已有凭据？手动登录").performClick()
        rule.onNodeWithText("验证并登录").assertExists()
        rule.onNodeWithText("收起手动登录").performClick()
        rule.onNodeWithText("验证并登录").assertDoesNotExist()
        rule.runOnIdle { account.value = plugin.copy(webLoginAuthorizeUrl = "http://example.invalid/authorize") }
        rule.onNodeWithText("继续授权").assertIsNotEnabled()
    }

    @Test
    fun manualLoginPreservesConfigurationHintWithoutConsoleInstructions() {
        val hint = "当前插件尚未配置官方授权服务"
        val manual = plugin.copy(webLoginAuthorizeUrl = null, webLoginHint = hint)
        val account = render(manual)
        rule.onNodeWithText("继续授权").assertDoesNotExist()
        rule.onNodeWithText(hint).assertIsDisplayed()
        rule.onNodeWithText("验证并登录").assertExists()
        rule.runOnIdle { account.value = manual.copy(webLoginHint = "请按 F12 打开控制台执行命令") }
        rule.onNodeWithText("F12", substring = true).assertDoesNotExist()
        rule.onNodeWithText("验证并登录").assertExists()
    }
}
