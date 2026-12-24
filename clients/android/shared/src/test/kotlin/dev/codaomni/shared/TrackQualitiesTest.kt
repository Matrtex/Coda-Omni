// 验证动态音质、插件静态声明和未声明状态，以及自定义档位的原始标识。

package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TrackQualitiesTest {
    @Test
    fun manualSwitchRejectsTrialAndMismatchedQualityButAllowsLegacyResponses() {
        val target = QualityTierOption("HQ-Plus", "录音室", "")
        val legacy = ResolvedAudioModel("mock", "录音室")
        assertNull(legacy.qualitySwitchIssue(target))
        assertNull(legacy.copy(qualityId = "HQ-Plus").qualitySwitchIssue(target))
        assertNotNull(legacy.copy(qualityId = "hq-plus").qualitySwitchIssue(target))
        assertNotNull(legacy.copy(qualityId = "standard").qualitySwitchIssue(target))
        assertNotNull(legacy.copy(isTrial = true, qualityId = "HQ-Plus").qualitySwitchIssue(target))
        assertEquals(target.id, JSONObject("""{"quality":null}""").resolvedQualityId(target.id))
        assertEquals(target.id, JSONObject("""{"quality":" "}""").resolvedQualityId(target.id))
        assertEquals("high", JSONObject("""{"qualityId":"high"}""").resolvedQualityId(target.id))
        assertTrue(JSONObject("""{"trial":true}""").isTrialAudio())
        assertTrue(JSONObject("""{"isTrial":true}""").isTrialAudio())
        assertTrue(JSONObject("""{"status":"trial_only"}""").isTrialAudio())
        assertFalse(JSONObject().isTrialAudio())
    }

    @Test
    fun trackOverridesProfileWithoutHidingLockedOptions() {
        val result = parseTrackQualitiesJson(
            JSONObject(
                """
                {
                  "items": [
                    {"quality":"HQ-Plus","title":"录音室","available":false,"reason":"需要会员"},
                    {"id":"high","label":"高清"},
                    {"id":"HQ-Plus","label":"重复档位"}
                  ],
                  "supportsQualitySwitch":true,
                  "profile":{"qualities":["standard"],"defaultQuality":"standard","supportsQualitySwitch":false}
                }
                """.trimIndent(),
            ),
            "sample",
        )
        assertEquals(listOf("HQ-Plus", "high"), result.menuQualities.map { it.id })
        assertFalse(result.menuQualities.first().available)
        assertEquals("需要会员", result.menuQualities.first().reason)
        assertEquals("high", result.defaultQuality)
        assertEquals("高清 · 320 kbps", result.currentLabel("high", "极高 · 320 kbps"))
        assertEquals("试听片段 · 30s", result.currentLabel("high", "试听片段 · 30s"))
    }

    @Test
    fun onlyDeclaredMultipleTiersExpand() {
        val profile = JSONObject("""{"qualities":[{"id":"Custom-X","label":"原声"},{"id":"B","selectable":false}]}""")
        val result = parseTrackQualitiesJson(JSONObject("""{"qualities":[]}"""), "sample", profile = profile)
        assertEquals("Custom-X", result.defaultQuality)
        assertEquals(2, result.menuQualities.size)
        assertFalse(result.menuQualities.last().selectable)
        val locked = JSONObject("""{"supportsQualitySwitch":false,"qualities":["Custom-X","B"]}""")
        assertTrue(parseTrackQualitiesJson(locked, "sample").menuQualities.isEmpty())
        val single = JSONObject("""{"qualities":["Custom-X"]}""")
        assertTrue(parseTrackQualitiesJson(single, "sample", profile = profile).menuQualities.isEmpty())
        assertTrue(parseTrackQualitiesJson(null, "sample").menuQualities.isEmpty())
    }
}
