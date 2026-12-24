// Apple 全端本地纯插件引擎单曲音质能力目录与严格单源音频调用辅助。

import Foundation

func resolvedQualityId(_ audio: [String: Any], requested: String) -> String {
    let id = jsonStr(audio, "quality")
    if !id.isEmpty { return id }
    let alternate = jsonStr(audio, "qualityId")
    return alternate.isEmpty ? requested : alternate
}

func isTrialAudio(_ audio: [String: Any]) -> Bool {
    (audio["isTrial"] as? Bool) == true || (audio["trial"] as? Bool) == true || (audio["status"] as? String) == "trial_only"
}

extension LocalPluginEngine {
    public func getTrackQualities(song: SongModel) async -> TrackQualitiesResult {
        guard let (rec, host) = await findHost(forSource: song.sourceId) else {
            return TrackQualitiesResult(sourceId: song.sourceId)
        }
        var response: [String: Any] = [:]
        if host.hasCapability(sourceId: rec.sourceId, cap: "playback.audio@1"),
           let raw = try? await host.invoke(
               sourceId: rec.sourceId,
               capability: "playback.audio@1",
               method: "getTrackQualities",
               args: [songToPluginDict(song)]
           ) {
            if let rows = raw as? [Any] {
                response["qualities"] = rows
            } else if let dict = raw as? [String: Any] {
                response = dict
            }
        }
        response["profile"] = readPluginProfileDict(rec)
        return parseTrackQualitiesDict(response, fallbackSourceId: rec.sourceId, fallbackSourceName: rec.name)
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
                let q = resolvedQualityId(r, requested: tier)
                let br = (r["bitrate"] as? Double) ?? (r["bitrate"] as? Int).map(Double.init)
                let hdrs = (r["headers"] as? [String: String]) ?? [:]
                let isTrial = isTrialAudio(r)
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
        for src in sources {
            let sid = jsonStr(src, "id")
            if sid.lowercased() == rec.sourceId.lowercased() {
                return src["profile"] as? [String: Any]
            }
        }
        return nil
    }
}
