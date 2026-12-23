// 插件网页登录测试，覆盖来源约束、一次性回调、会话时效与凭据长度。

package dev.codaomni.shared

import dev.codaomni.shared.PluginWebAuthorization.Result
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.TimeUnit

class PluginWebAuthorizationTests {
    private val client = BridgeApiClient()
    private val page = "https://login.example.invalid/authorize?locale=zh"
    private val platform = PlatformAccountModel(
        sourceId = "test", name = "测试", shortName = "测", supported = true, loggedIn = false,
        supportsQr = false, supportsSms = false, supportsCookie = true,
        supportsWebLogin = true, webLoginAuthorizeUrl = page, hasLibrary = false,
    )

    private fun open() = requireNotNull(PluginWebAuthorization.open(client, platform))
    private fun callback(request: PluginWebAuthorization, result: String = "credential=value"): String {
        val stateField = request.launchUrl.substringAfter('#').substringBefore('&')
        return "codaomni-auth://complete#$stateField&$result"
    }

    @Test
    fun acceptsOnlyCleanHttpsAndEnabledTargets() {
        for (bad in listOf(
            null, "", "http://login.example.invalid", "javascript:void(0)", "file:///tmp/auth", "https:relative",
            "https://a@host.example.invalid", "https://u:p@host.example.invalid", "https://name\\@host.example.invalid",
            "https://host.example.invalid:0", "https://host.example.invalid:70000", "$page#", "$page#state=x",
            "$page\n", "$page ", "$page\t", "https://example.invalid/" + "a".repeat(4096),
        )) {
            assertNull(PluginWebAuthorization.open(client, platform.copy(webLoginAuthorizeUrl = bad)))
        }
        assertNull(PluginWebAuthorization.open(client, platform.copy(enabled = false)))
        assertNull(PluginWebAuthorization.open(client, platform.copy(supported = false)))
        assertNull(PluginWebAuthorization.open(client, platform.copy(authorizationBridgeUrl = "https://bridge.example.invalid")))
        assertFalse(open().matches(client, "other"))
    }

    @Test
    fun returnsOriginalCredentialOnceAndKeepsStatePrivate() {
        val request = open()
        assertTrue(request.launchUrl.startsWith("$page#"))
        assertTrue(Regex("state=[a-f0-9]{32}&client=native").matches(request.launchUrl.substringAfter('#')))
        assertNotEquals(open().launchUrl, request.launchUrl)
        val url = callback(request, "credential=A%2BB%2FC%3D%26%25+%E5%A5%BD")
        val result = request.finish("https://LOGIN.EXAMPLE.invalid:443/signin", url)
        assertEquals("A+B/C=&% 好", (result as Result.Authorized).credential)
        assertEquals(Result.Invalid, request.finish(page, url))
    }

    @Test
    fun cancellationCloseAndExpiryAreTerminal() {
        val cancelled = open()
        assertEquals(Result.Cancelled, cancelled.finish(page, callback(cancelled, "error=cancelled")))
        assertEquals(Result.Invalid, cancelled.finish(page, callback(cancelled)))
        val closed = open()
        closed.close()
        assertEquals(Result.Invalid, closed.finish(page, callback(closed)))
        val expired = open()
        val afterTimeout = System.nanoTime() + TimeUnit.MINUTES.toNanos(5)
        assertEquals(Result.Invalid, expired.finishAt(page, callback(expired), afterTimeout))
        assertEquals(Result.Invalid, expired.finish(page, callback(expired)))
    }

    @Test
    fun rejectsCrossOriginStaleStateAndModifiedCallback() {
        for (origin in listOf(
            null, "", "https://login.example.invalid:8443", "http://login.example.invalid", "https://login.example.invalid.other",
            "https://other.login.example.invalid", "https://user@login.example.invalid",
        )) {
            val request = open()
            assertEquals(Result.Invalid, request.finish(origin, callback(request)))
        }
        assertEquals(Result.Invalid, open().finish(page, callback(open())))
        for (prefix in listOf(
            "other://complete#", "codaomni-auth://complete.example.invalid#", "codaomni-auth://complete/path#",
            "codaomni-auth://complete?query#", "codaomni-auth://complete:80#", "codaomni-auth://user@complete#",
        )) {
            val request = open()
            assertEquals(Result.Invalid, request.finish(page, prefix + callback(request).substringAfter('#')))
        }
    }

    @Test
    fun rejectsAmbiguousOrInvalidValuesAndLimitsUtf8Bytes() {
        for (bad in listOf(
            "state=other", "credential=", "credential=++", "credential=%", "credential=a%00b", "credential=A%0Ab",
            "credential=%FF", "credential=%C2%85", "credential=ok&credential=other", "credential=ok&error=cancelled",
            "credential=value&state=other", "credential=x#", "error=other", "other=x", "credential=" + "a".repeat(8193),
            "credential=" + "%C3%A9".repeat(4097),
        )) {
            val request = open()
            assertEquals(Result.Invalid, request.finish(page, callback(request, bad)))
        }
        val request = open()
        val result = request.finish(page, callback(request, "credential=" + "%C3%A9".repeat(4096)))
        assertEquals(8192, (result as Result.Authorized).credential.toByteArray().size)
    }
}
