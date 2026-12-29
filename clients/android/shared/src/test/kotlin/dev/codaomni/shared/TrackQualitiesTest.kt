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
    fun declaredNamesAndReadOnlyExtensionsFollowThePlayingRow() {
        val info = parseTrackQualitiesJson(JSONObject("""{"qualities":[
            {"id":"hires","label":"录音室原版"},{"id":"Mix","label":"现场混音"}
        ]}"""), "demo")
        fun check(id: String, actual: String, expected: String, selected: String, selectable: Boolean) {
            val root = JSONObject().put("url", "mock:ok").put("quality", id)
                .put("qualityLabel", "扩展回执").put("actualQuality", actual)
            val audio = parseAudioResponse(root, "demo", "来源", "", false, catalog = info)
            val current = info.playingQuality(audio.qualityId, audio.qualityLabel, audio.actualQualityId)
            assertEquals(expected, current.label)
            assertEquals(selected, current.id)
            val row = current.menu.single { it.id == current.id }
            assertEquals(current.label, row.label)
            assertEquals(selectable, row.selectable)
            assertEquals(listOf("hires", "Mix"), current.menu.filter { it.selectable }.map { it.id })
        }
        check(" HIRES ", "", "录音室原版", "hires", true)
        check("hires", "MIX", "现场混音", "Mix", true)
        check("custom", "", "扩展回执", "custom", false)
        val fixed = info.copy(supportsQualitySwitch = false)
        assertTrue(fixed.playingQuality("custom", "扩展回执").menu.isEmpty())
    }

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
        assertEquals("录音室 · 320 kbps", result.currentLabel("HQ-Plus", "未知音质 · 320 kbps"))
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

    @Test
    fun aliasesAreLocalizedWithoutChangingTheProtocolId() {
        val groups = mapOf(
            "标准" to "standard 128k low", "较高" to "higher 192k medium", "高质量" to "aac-256 aac256 aac_256",
            "极高" to "exhigh high 320k hq", "无损" to "alac lossless sq flac", "试听" to "trial preview",
            "Hi-Res" to "hires hr hi-res hi_res flac24bit",
            "音效" to "jyeffect effect surround", "全景声" to "sky atmos dolby spatial immersive",
            "母带" to "jymaster master",
        )
        for ((expected, aliases) in groups) {
            for (alias in aliases.split(" ")) {
                for (id in listOf(alias, alias.uppercase())) {
                    val tier = parseTrackQualityOption(JSONObject().put("id", id).put("label", alias))!!
                    assertEquals(id, tier.id)
                    assertEquals(expected, tier.label)
                    assertEquals(expected, MusicFormatters.qualityName("custom", id))
                    assertEquals("$expected · 320 kbps", MusicFormatters.formatQualityLabel(id, 320000.0))
                }
            }
        }
        assertEquals("未知音质", MusicFormatters.qualityName("brand_new", "BRAND_NEW"))
        assertEquals("Studio Live", MusicFormatters.qualityName("studio", "Studio Live"))
        val merged = parseTrackQualitiesJson(JSONObject("""{
            "qualities":[{"id":"high","label":"HIGH"},{"id":"custom","label":"录音室"}],
            "profile":{"qualities":[{"id":"high","label":"清晰","bitrateKbps":320},{"id":"custom","label":"HQ"}]}
        }"""), "one")
        assertEquals(listOf("清晰", "录音室"), merged.qualities.map { it.label })
        assertEquals("320k", merged.qualities.first().tag)
    }

    @Test
    fun tiersRespectAccountAvailabilityAndUnratedEffects() {
        val info = parseTrackQualitiesJson(JSONObject("""{"qualities":[
            {"id":"low","bitrateKbps":128},{"id":"hq","bitrateKbps":320},
            {"id":"vip","bitrateKbps":960,"requiresVip":true},
            {"id":"off","available":false},{"id":"blocked","selectable":false},{"id":"spatial"}
        ]}"""), "one")
        assertEquals(listOf("hq", "low", "spatial"), info.playbackTiers("", false))
        assertEquals(listOf("hq", "low", "spatial"), info.playbackTiers("vip", false))
        assertEquals(listOf("spatial", "vip", "hq", "low"), info.playbackTiers("spatial", true))
        assertEquals(listOf("low", "spatial"), info.playbackTiers("low", true))
        assertTrue(info.copy(supportsQualitySwitch = false).menuQualities.isEmpty())
        assertEquals(listOf("low"), info.copy(supportsQualitySwitch = false).playbackTiers("", false))
    }

    @Test
    fun structuredErrorsAndTrialsNeverPretendToBeFullAudio() {
        for (code in listOf("source_not_installed", "vip_required", "copyright_restricted", "region_locked",
            "drm_protected", "login_required", "quality_unsupported", "network_error", "unavailable")) {
            val failure = parseAudioResponse(JSONObject().put("reason", code), "one", "模拟", "", true, status = 404)
            assertEquals(code, failure.unavailableReason)
            assertFalse(failure.unavailableMessage!!.contains("登录"))
        }
        val root = JSONObject("""{"status":"trial_only","audio":{"url":"mock:test","quality":"HQ"}}""")
        assertEquals("试听", parseAudioResponse(root, "one", "模拟", "", true).qualityLabel)
        root.put("trialDurationMs", 15_000)
        assertEquals("试听 · 15s", parseAudioResponse(root, "one", "模拟", "", true).qualityLabel)
        root.put("sourceId", "other")
        assertTrue(parseAudioResponse(root, "one", "模拟", "", true).unavailable)
    }

    @Test
    fun catalogAndFullAudioExpireIndependentlyAndNeverCrossSessions() {
        var now = 0L
        val cache = PlaybackCache { now }
        val song = SongModel("1", "one", "曲目")
        val audio = ResolvedAudioModel("mock:full", "无损")
        cache.saveStream(0, song, "", true, audio)
        cache.saveStream(0, song, "hq", false, audio.copy(isTrial = true))
        cache.saveCatalog(0, song, TrackQualitiesModel("one"))
        assertNull(cache.stream(song, "hq", false))
        assertNull(cache.catalog(song.copy(sourceId = "two")))
        now = 29_999
        assertNotNull(cache.catalog(song))
        now++
        assertNull(cache.catalog(song))
        assertEquals(audio, cache.stream(song, "", true))
        now = 180_000
        assertNull(cache.stream(song, "", true))
        cache.saveStream(0, song, "", true, audio)
        cache.invalidate()
        assertNull(cache.stream(song, "", true))
        assertTrue(runCatching { cache.saveStream(0, song, "", true, audio) }.isFailure)
    }

    @Test
    fun disabledAlacStaysVisibleAndOverseasResolveTimeoutIsRelaxed() {
        val result = parseTrackQualitiesJson(
            JSONObject(
                """
                {
                  "supportsQualitySwitch": true,
                  "defaultQuality": "aac-256",
                  "qualities": [
                    {"id": "aac-256", "label": "aac-256", "badge": "VIP", "available": true, "selectable": true},
                    {"id": "higher", "label": "官方试听预览", "badge": "预览", "available": true, "selectable": true}
                  ],
                  "profile": {
                    "qualities": [
                      {"id": "alac", "label": "alac", "badge": "暂停", "available": false, "selectable": false},
                      {"id": "aac-256", "label": "高质量", "available": true, "selectable": true},
                      {"id": "higher", "label": "官方试听预览", "available": true, "selectable": true}
                    ]
                  }
                }
                """.trimIndent(),
            ),
            "demo",
        )
        assertEquals(listOf("alac", "aac-256", "higher"), result.menuQualities.map { it.id })
        assertEquals("无损", result.menuQualities[0].label)
        assertFalse(result.menuQualities[0].available)
        assertFalse(result.menuQualities[0].selectable)
        assertEquals("暂不可用", result.menuQualities[0].reason)
        assertEquals("高质量", result.menuQualities[1].label)
        assertEquals("aac-256", result.defaultQuality)
        assertEquals(listOf("aac-256", "higher"), result.playbackTiers("", true))

        assertEquals(STANDARD_AUDIO_RESOLVE_TIMEOUT_MS, resolveAudioTimeoutMs(overseas = false, profile = null))
        assertEquals(EXTENDED_AUDIO_RESOLVE_TIMEOUT_MS, resolveAudioTimeoutMs(overseas = true, profile = null))
        assertEquals(
            45_000L,
            resolveAudioTimeoutMs(overseas = false, profile = JSONObject("""{"playback":{"resolveTimeoutMs":45000}}""")),
        )
        assertEquals(
            MAX_PLUGIN_RESOLVE_TIMEOUT_MS,
            resolveAudioTimeoutMs(overseas = false, profile = JSONObject("""{"playback":{"resolveTimeoutMs":999999}}""")),
        )
    }

    @Test
    fun parseAudioResponsePrioritizesTrialAndActualQualityOverLogicalCatalog() {
        val catalog = parseTrackQualitiesJson(
            JSONObject(
                """
                {
                  "supportsQualitySwitch": true,
                  "qualities": [
                    {"id": "alac", "label": "无损", "available": true, "selectable": true},
                    {"id": "aac-256", "label": "高质量", "available": true, "selectable": true},
                    {"id": "higher", "label": "较高", "available": true, "selectable": true}
                  ]
                }
                """.trimIndent(),
            ),
            "itunes",
        )
        val downgraded = parseAudioResponse(
            JSONObject("""{"status":"playable","audio":{"url":"mock:hq","quality":"alac","actualQuality":"aac-256","bitrate":256000}}"""),
            "itunes", "Apple Music", "alac", true, catalog = catalog,
        )
        assertEquals("alac", downgraded.qualityId)
        assertEquals("aac-256", downgraded.actualQualityId)
        assertEquals("高质量 · 256 kbps", downgraded.qualityLabel)
        assertEquals("高质量 · 256 kbps", catalog.currentLabel(downgraded.qualityId, downgraded.qualityLabel, downgraded.actualQualityId))

        val trialHigher = parseAudioResponse(
            JSONObject("""{"status":"trial_only","audio":{"url":"mock:trial","quality":"higher","actualQuality":"alac","isTrial":true}}"""),
            "itunes", "Apple Music", "alac", true, catalog = catalog,
        )
        assertTrue(trialHigher.isTrial)
        assertEquals("试听", trialHigher.qualityLabel)

        val fullHigher = parseAudioResponse(
            JSONObject("""{"status":"playable","audio":{"url":"mock:higher","quality":"higher","isTrial":false}}"""),
            "itunes", "Apple Music", "higher", true, catalog = catalog,
        )
        assertFalse(fullHigher.isTrial)
        assertEquals("较高", fullHigher.qualityLabel)

        // 冲突目录与占位 ID：higher 目录标「官方试听预览」时不覆盖非试听回执，未知占位 ID 收敛为「未知音质」。
        val conflictCatalog = parseTrackQualitiesJson(
            JSONObject(
                """
                {
                  "supportsQualitySwitch": true,
                  "qualities": [
                    {"id": "higher", "label": "官方试听预览", "available": true, "selectable": true},
                    {"id": "custom-raw", "label": "custom-raw", "available": true, "selectable": true},
                    {"id": "custom-studio", "label": "录音室母带", "available": true, "selectable": true}
                  ]
                }
                """.trimIndent(),
            ),
            "itunes",
        )
        val conflictHigher = parseAudioResponse(
            JSONObject("""{"status":"playable","audio":{"url":"mock:higher","quality":"higher","isTrial":false}}"""),
            "itunes", "Apple Music", "higher", true, catalog = conflictCatalog,
        )
        assertEquals("较高", conflictHigher.qualityLabel)
        assertEquals("较高", conflictCatalog.currentLabel("higher", conflictHigher.qualityLabel))
        val rawPlaceholder = parseAudioResponse(
            JSONObject("""{"status":"playable","audio":{"url":"mock:raw","quality":"custom-raw","isTrial":false}}"""),
            "itunes", "Apple Music", "custom-raw", true, catalog = conflictCatalog,
        )
        assertEquals("未知音质", rawPlaceholder.qualityLabel)
        assertEquals("录音室母带", conflictCatalog.currentLabel("custom-studio", "未知音质"))
    }
}
