// 注入敏感字段，验证导出只含白名单事件与安全版本号，音源许可默认关闭。
package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DiagnosticPrivacyTest {
    @Test
    fun exportOnlyContainsTypedValues() {
        val secrets = listOf(
            "Cookie: session=private", "Bearer mock-token", "https://invalid.test/play?sig=abc",
            "account-12345", "/storage/emulated/0/me", "C:\\private\\name", "[00:01]歌词正文",
            "function userScript() {}", "1.2.3\nAuthorization: secret",
        )
        repeat(300) { LocalDiagnostics.record(DiagnosticEvent.QR_CREATE, false) }
        secrets.forEach { LocalDiagnostics.record(DiagnosticEvent.PLUGIN, false, version = it) }
        LocalDiagnostics.record(DiagnosticEvent.PLUGIN, true, version = "1.20.3")
        LocalDiagnostics.record(DiagnosticEvent.WALL_PAGE, false, cursor = 23)
        LocalDiagnostics.record(DiagnosticEvent.FORMAT_ERROR, true)
        LocalDiagnostics.record(
            DiagnosticEvent.FORMAT_ERROR,
            false,
            stage = PlaybackStage.Duration,
            reason = PlaybackReason.ClockRejected,
        )
        LocalDiagnostics.record(
            DiagnosticEvent.DECODER_ERROR,
            false,
            stage = PlaybackStage.Decode,
            reason = PlaybackReason.FrameMismatch,
            deltaFrames = -4096L,
        )
        val report = LocalDiagnostics.export()
        secrets.forEach { assertFalse(report.contains(it)) }
        assertFalse(report.contains("secret"))
        assertFalse(report.contains("127.0.0.1"))
        assertFalse(report.contains("/api/proxy/stream/"))
        assertTrue(report.contains("version=1.20.3"))
        assertTrue(report.contains("direct WALL_PAGE") && report.contains("cursor=23"))
        assertTrue(report.contains("bridge FORMAT_ERROR") && report.contains("durationMs="))
        assertTrue(report.contains("stage=Duration reason=ClockRejected"))
        assertTrue(report.contains("stage=Decode reason=FrameMismatch frameDelta=-4096"))
        assertTrue(report.trim().lines().size == 241)
    }

    @Test
    fun bridgeAndDirectResolutionPreserveOnlyExplicitCacheGrants() {
        val audio = JSONObject().put("url", "mock:full").put("quality", "HQ").put("cacheAllowed", true)
        val response = JSONObject().put("audio", audio).put("cacheAccountScope", "one")
        fun parse(data: JSONObject) = parseAudioResponse(data, "demo", "示例", "HQ", true)
        assertTrue(parse(audio).cacheAllowed)
        assertEquals("one", parse(response).cacheAccountScope)
        assertTrue(parse(response).cacheAllowed)
        assertFalse(parse(response.put("cacheable", false)).cacheAllowed)
        response.remove("cacheable")
        assertFalse(parse(response.put("trial", true)).cacheAllowed)
    }

    @Test
    fun explicitCachePermissionCannotOverrideTrialOrMissingQuality() {
        val source = JSONObject().put("quality", "studio")
        assertFalse(source.permitsAudioCache())
        assertTrue(source.put("allowCache", true).permitsAudioCache())
        assertFalse(source.put("cacheable", false).permitsAudioCache())
        assertFalse(source.put("cacheable", true).put("trial", true).permitsAudioCache())
        assertFalse(JSONObject().put("cacheAllowed", true).permitsAudioCache())
    }
}
