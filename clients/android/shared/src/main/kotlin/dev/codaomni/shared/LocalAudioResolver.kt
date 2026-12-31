// 本机音源按账号可用档位顺序解析，优先完整流且保留试听结果，手选档绝不降级。
package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

internal const val STANDARD_AUDIO_RESOLVE_TIMEOUT_MS = 12_000L
internal const val EXTENDED_AUDIO_RESOLVE_TIMEOUT_MS = 40_000L
internal const val MIN_PLUGIN_RESOLVE_TIMEOUT_MS = 8_500L
internal const val MAX_PLUGIN_RESOLVE_TIMEOUT_MS = 60_000L

/** 根据插件是否为海外源或 profile.playback.resolveTimeoutMs 通用声明，计算单曲解析超时上限。 */
internal fun resolveAudioTimeoutMs(overseas: Boolean, profile: JSONObject? = null): Long {
    val declared = profile?.optJSONObject("playback")?.optLong("resolveTimeoutMs", 0L) ?: 0L
    if (declared > 0L) {
        return declared.coerceIn(MIN_PLUGIN_RESOLVE_TIMEOUT_MS, MAX_PLUGIN_RESOLVE_TIMEOUT_MS)
    }
    return if (overseas) EXTENDED_AUDIO_RESOLVE_TIMEOUT_MS else STANDARD_AUDIO_RESOLVE_TIMEOUT_MS
}

suspend fun LocalPluginEngine.resolveAudio(
    song: SongModel,
    quality: String = "",
    allowCrossSourceFallback: Boolean = false,
    allowQualityDowngrade: Boolean = true,
): ResolvedAudioModel? {
    val version = playbackCache.generation.value
    val pair = findHostForSource(song.sourceId)
    var result = if (pair == null) {
        audioFailure(song.sourceId, "source_not_installed")
    } else {
        val (rec, host) = pair
        val profile = readPluginProfileJson(rec)
        val track = playbackCache.catalog(song) ?: parseTrackQualitiesJson(
            songToPluginJson(song), rec.sourceId, rec.name, profile,
        )
        val timeoutMs = resolveAudioTimeoutMs(rec.overseas, profile)
        withTimeoutOrNull(timeoutMs) {
            if (!host.hasCapability(rec.sourceId, "playback.audio@1")) return@withTimeoutOrNull audioFailure(rec.name)
            invokeResolveAudio(host, rec.sourceId, rec.name, song, quality.trim(), allowQualityDowngrade, song.durationMs, track)
        } ?: audioFailure(song.sourceId, "network_error")
    }
    playbackCache.check(version)
    if (allowQualityDowngrade && song.sourceId != "local" && result.unavailable &&
        (result.unavailableReason == "unavailable" ||
            (result.unavailableReason == "source_not_installed" && listInstalledSources().none { it.sourceId == song.sourceId }))
    ) {
        result = withTimeoutOrNull(15_000L) { lxSources.resolve(song, quality.ifBlank { "lossless" }) } ?: result
        playbackCache.check(version)
    }
    if (!allowCrossSourceFallback || !allowQualityDowngrade || (!result.unavailable && !result.isTrial)) return result
    return resolveAlternate(song, quality, result).also { playbackCache.check(version) }
}

private suspend fun LocalPluginEngine.invokeResolveAudio(
    host: QuickJsPluginHost,
    sourceId: String,
    sourceName: String,
    song: SongModel,
    quality: String,
    automatic: Boolean,
    targetDurationMs: Long,
    catalog: TrackQualitiesModel = TrackQualitiesModel(sourceId),
): ResolvedAudioModel {
    val session = loadAuthSession(sourceId)
    val vip = session?.optJSONObject("membership")?.optBoolean("isVip") == true
    val loggedIn = !session?.optCleanString("credential").isNullOrBlank()
    val tiers = if (automatic) catalog.playbackTiers(quality, vip) else listOf(quality)
    if (tiers.isEmpty()) {
        val locked = !vip && catalog.playbackTiers(quality, true).isNotEmpty()
        return audioFailure(sourceName, if (locked) "vip_required" else "quality_unsupported")
    }
    val songObj = songToPluginJson(song)
    var preview: ResolvedAudioModel? = null
    var failure = audioFailure(sourceName)
    for (tier in tiers) {
        currentCoroutineContext().ensureActive()
        val response = runCatching {
            host.invoke(sourceId, "playback.audio@1", "getAudioSource", JSONArray().put(songObj).put(tier))
        }.getOrElse { JSONObject().put("message", it.message) }
        currentCoroutineContext().ensureActive()
        val obj = when (response) {
            is JSONObject -> response
            is String -> JSONObject().put("url", response)
            else -> JSONObject()
        }
        val model = parseAudioResponse(obj, sourceId, sourceName, tier, loggedIn, catalog = catalog)
        if (model.unavailable) {
            if (model.unavailableReason != "unavailable") failure = model
            if (model.unavailableReason in listOf("copyright_restricted", "region_locked", "drm_protected")) break
            continue
        }
        if (!automatic && model.qualityId != tier) {
            releaseLocalStream(model.url)
            return audioFailure(sourceName, "quality_unsupported")
        }
        val stream = validateResolvedAudioStream(model, targetDurationMs)
        if (stream == null) {
            failure = audioFailure(sourceName, "network_error")
        } else if (!stream.isTrial) {
            preview?.let { releaseLocalStream(it.url) }
            return stream
        } else if (preview == null) preview = stream else releaseLocalStream(stream.url)
    }
    return preview ?: failure
}

private suspend fun LocalPluginEngine.resolveAlternate(
    song: SongModel,
    quality: String,
    primaryResult: ResolvedAudioModel,
): ResolvedAudioModel {
    // 仅当显式开启 allowCrossSourceFallback 时才允许跨源检索替换
    val primaryArtist = song.artistText.substringBefore('/').trim()
    val query = if (primaryArtist.isBlank() || primaryArtist == "未知歌手") song.title else "${song.title} $primaryArtist"
    val others = enabledHosts().filter { (rec, host) ->
        !rec.sourceId.equals(song.sourceId, true) &&
            host.hasCapability(rec.sourceId, "search@1") &&
            host.hasCapability(rec.sourceId, "playback.audio@1")
    }
    val ranked = coroutineScope {
        others.map { (rec, host) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(3_200L) {
                    val cands = searchSongs(query, rec.sourceId)
                    val best = cands.take(8)
                        .mapNotNull { c -> scoreCrossMatchCandidate(song, rec.sourceId, c)?.let { it to c } }
                        .maxByOrNull { it.first }
                        ?: return@withTimeoutOrNull null
                    Triple(best.first, rec to host, best.second)
                }
            }
        }.awaitAll().filterNotNull().sortedByDescending { it.first }
    }
    val officialCandidates = ranked.filter { it.first >= 200 }
    val ugcCandidates = ranked.filter { it.first < 200 }

    suspend fun resolveFirstFull(batch: List<Triple<Int, Pair<InstalledLocalPlugin, QuickJsPluginHost>, SongModel>>): ResolvedAudioModel? {
        if (batch.isEmpty()) return null
        return coroutineScope {
            batch.map { (score, pair, hit) ->
                async(Dispatchers.IO) {
                    withTimeoutOrNull(3_500L) {
                        val dur = if (song.durationMs > 0L) song.durationMs else hit.durationMs
                        invokeResolveAudio(
                            host = pair.second,
                            sourceId = pair.first.sourceId,
                            sourceName = pair.first.name,
                            song = hit,
                            quality = quality.ifBlank { "lossless" },
                            automatic = false,
                            targetDurationMs = dur,
                        ).takeIf { !it.unavailable && !it.isTrial }?.let { score to it }
                    }
                }
            }.awaitAll().filterNotNull().maxByOrNull { it.first }?.second
        }
    }

    return resolveFirstFull(officialCandidates)
        ?: resolveFirstFull(ugcCandidates.take(2))
        ?: primaryResult
}
