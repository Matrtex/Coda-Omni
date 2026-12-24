// Apple 全端本地纯插件引擎单曲音质能力目录与严格单源音频调用辅助。

import Foundation

extension LocalPluginEngine {
    public func getTrackQualities(song: SongModel) async -> TrackQualitiesResult {
        guard let (rec, host) = await findHost(forSource: song.sourceId) else {
            return TrackQualitiesResult(sourceId: song.sourceId)
        }
        let profile = readPluginProfileDict(rec)
        var dynamicTiers: [AudioQualityTier] = []
        if host.hasCapability(sourceId: rec.sourceId, cap: "playback.audio@1"),
           let raw = try? await host.invoke(
               sourceId: rec.sourceId,
               capability: "playback.audio@1",
               method: "getTrackQualities",
               args: [songToPluginDict(song)]
           ) {
            if let rows = raw as? [[String: Any]] {
                dynamicTiers = rows.compactMap(parseTrackQualityTier)
            } else if let dict = raw as? [String: Any] {
                dynamicTiers = parseTrackQualitiesDict(dict, fallbackSourceId: rec.sourceId, fallbackSourceName: rec.name).qualities
            }
        }

        let finalTiers: [AudioQualityTier]
        if !dynamicTiers.isEmpty {
            finalTiers = dynamicTiers
        } else if let rows = profile?["qualities"] as? [[String: Any]] {
            finalTiers = rows.compactMap(parseTrackQualityTier)
        } else {
            finalTiers = []
        }

        let defaultQuality = (profile?["defaultQuality"] as? String) ?? finalTiers.first(where: { $0.available })?.id
        let supportsSwitch = (profile?["supportsQualitySwitch"] as? Bool)
            ?? (finalTiers.filter { $0.available && $0.selectable }.count > 1)
        return TrackQualitiesResult(
            sourceId: rec.sourceId,
            sourceName: rec.name,
            supportsQualitySwitch: supportsSwitch,
            defaultQuality: defaultQuality,
            qualities: finalTiers
        )
    }

    func invokeAudioSourceStrict(
        host: JscPluginHost,
        sourceId: String,
        sourceName: String,
        song: SongModel,
        quality: String,
        allowQualityDowngrade: Bool
    ) async -> ResolvedAudioResult? {
        let dict = songToPluginDict(song)
        let order = ["standard", "higher", "exhigh", "lossless", "hires", "jymaster"]
        var tiers = [quality]
        if allowQualityDowngrade {
            let idx = order.firstIndex(of: quality) ?? 3
            for i in stride(from: idx - 1, through: 0, by: -1) where order[i] != quality {
                tiers.append(order[i])
            }
        }
        var lastUnavailable: ResolvedAudioResult?
        for tier in tiers {
            var r = (try? await host.invoke(sourceId: sourceId, capability: "playback.audio@1", method: "getAudioSource", args: [dict, tier])) as? [String: Any]
            if r == nil {
                r = (try? await host.invoke(sourceId: sourceId, capability: "playback.audio@1", method: "resolveAudio", args: [dict, tier])) as? [String: Any]
            }
            guard let r else { continue }
            if (r["unavailable"] as? Bool) == true {
                let reason = jsonStr(r, "reason").isEmpty ? "unavailable" : jsonStr(r, "reason")
                let message = jsonStr(r, "message").isEmpty ? "\(sourceName) 暂不可播放该曲目" : jsonStr(r, "message")
                lastUnavailable = ResolvedAudioResult(
                    url: "",
                    qualityLabel: "暂不可播",
                    unavailable: true,
                    unavailableReason: reason,
                    unavailableMessage: message,
                    sourceName: sourceName
                )
                continue
            }
            let url = jsonStr(r, "url")
            if !url.isEmpty {
                let q = jsonStr(r, "quality").isEmpty ? tier : jsonStr(r, "quality")
                let br = (r["bitrate"] as? Double) ?? (r["bitrate"] as? Int).map(Double.init)
                let hdrs = (r["headers"] as? [String: String]) ?? [:]
                let isTrial = (r["isTrial"] as? Bool) ?? (r["trial"] as? Bool) ?? false
                let label = isTrial ? "试听片段 · 30s" : MusicFormatters.formatQualityLabel(quality: q, bitrate: br)
                return ResolvedAudioResult(
                    url: url,
                    qualityLabel: label,
                    headers: hdrs,
                    isTrial: isTrial,
                    qualityId: q,
                    sourceName: sourceName
                )
            }
        }
        return lastUnavailable
    }

    private func readPluginProfileDict(_ rec: InstalledLocalPlugin) -> [String: Any]? {
        let url = URL(fileURLWithPath: rec.dirPath).appendingPathComponent("plugin.json")
        guard let data = try? Data(contentsOf: url),
              let manifest = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let sources = manifest["sources"] as? [[String: Any]] else {
            return nil
        }
        for (idx, src) in sources.enumerated() {
            let sid = jsonStr(src, "id")
            if sid.lowercased() == rec.sourceId.lowercased() || idx == 0 {
                if let profile = src["profile"] as? [String: Any] {
                    return profile
                }
            }
        }
        return nil
    }
}
