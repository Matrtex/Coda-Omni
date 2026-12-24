// Apple 全端动态音质档位与单曲音质能力目录模型及 JSON 解析工具。

import Foundation

extension ResolvedAudioResult {
    /// 手动切换只接受所选档位的完整流，旧插件可省略实际档位。
    func qualitySwitchIssue(for target: AudioQualityTier) -> String? {
        if isTrial { return "仅返回试听片段，音质未切换" }
        let actual = qualityId.trimmingCharacters(in: .whitespacesAndNewlines)
        if !actual.isEmpty && actual != target.id {
            return "返回的档位与所选音质不符，音质未切换"
        }
        return nil
    }
}

/// 单曲或平台声明的单个音质档位定义（按来源平台真实能力动态渲染）。
public struct AudioQualityTier: Identifiable, Equatable, Sendable {
    public let id: String
    public let title: String
    public let badge: String
    public let available: Bool
    public let selectable: Bool
    public let reason: String?

    public init(
        id: String,
        title: String,
        badge: String,
        available: Bool = true,
        selectable: Bool = true,
        reason: String? = nil
    ) {
        self.id = id
        self.title = title
        self.badge = badge
        self.available = available
        self.selectable = selectable
        self.reason = reason
    }
}

/// 单曲可用音质能力查询结果。
public struct TrackQualitiesResult: Equatable, Sendable {
    public let sourceId: String
    public let sourceName: String
    public let supportsQualitySwitch: Bool
    public let defaultQuality: String?
    public let qualities: [AudioQualityTier]

    /// 保留禁用档位的原因，只有单档或明确关闭切换时隐藏菜单。
    public var menuQualities: [AudioQualityTier] {
        supportsQualitySwitch && qualities.count > 1 ? qualities : []
    }

    public func currentLabel(id: String, fallback: String) -> String {
        guard let tier = qualities.first(where: { $0.id == id }) else { return fallback }
        let name = MusicFormatters.formatQualityLabel(quality: id)
        guard fallback == name || fallback.hasPrefix(name + " · ") else { return fallback }
        return tier.title + String(fallback.dropFirst(name.count))
    }

    public init(
        sourceId: String,
        sourceName: String = "",
        supportsQualitySwitch: Bool = true,
        defaultQuality: String? = nil,
        qualities: [AudioQualityTier] = []
    ) {
        self.sourceId = sourceId
        self.sourceName = sourceName
        self.supportsQualitySwitch = supportsQualitySwitch
        self.defaultQuality = defaultQuality
        self.qualities = qualities
    }
}

func parseTrackQualityTier(_ row: [String: Any]) -> AudioQualityTier? {
    let id = ((row["id"] as? String) ?? (row["quality"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    guard !id.isEmpty else { return nil }
    let rawTitle = (row["label"] as? String) ?? (row["title"] as? String) ?? ""
    let title = rawTitle.isEmpty ? MusicFormatters.formatQualityLabel(quality: id) : rawTitle
    let rawBadge = (row["badge"] as? String) ?? (row["tag"] as? String) ?? (row["detail"] as? String) ?? ""
    let badge: String
    if !rawBadge.isEmpty {
        badge = rawBadge
    } else if let br = (row["bitrateKbps"] as? Int) ?? (row["bitrateKbps"] as? Double).map(Int.init), br > 0 {
        badge = "\(br)k"
    } else {
        badge = ""
    }
    let available = (row["available"] as? Bool) ?? true
    let selectable = (row["selectable"] as? Bool) ?? true
    let reason = (row["reason"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
    return AudioQualityTier(
        id: id,
        title: title,
        badge: badge,
        available: available,
        selectable: selectable,
        reason: (reason?.isEmpty ?? true) ? nil : reason
    )
}

private func parseTrackQualityTiers(_ value: Any?) -> [AudioQualityTier] {
    guard let rows = value as? [Any] else { return [] }
    var ids = Set<String>()
    var tiers: [AudioQualityTier] = []
    for item in rows {
        let row: [String: Any]
        if let object = item as? [String: Any] {
            row = object
        } else if let id = item as? String {
            row = ["id": id]
        } else {
            continue
        }
        if let tier = parseTrackQualityTier(row), ids.insert(tier.id).inserted {
            tiers.append(tier)
        }
    }
    return tiers
}

func parseTrackQualitiesDict(
    _ dict: [String: Any],
    fallbackSourceId: String,
    fallbackSourceName: String = ""
) -> TrackQualitiesResult {
    let profile = dict["profile"] as? [String: Any]
    var tiers = parseTrackQualityTiers(dict["qualities"])
    if tiers.isEmpty { tiers = parseTrackQualityTiers(dict["items"]) }
    if tiers.isEmpty { tiers = parseTrackQualityTiers(profile?["qualities"]) }
    let sourceId = ((dict["sourceId"] as? String) ?? "").isEmpty ? fallbackSourceId : ((dict["sourceId"] as? String) ?? fallbackSourceId)
    let sourceName = ((dict["sourceName"] as? String) ?? "").isEmpty ? fallbackSourceName : ((dict["sourceName"] as? String) ?? fallbackSourceName)
    let declared = (dict["defaultQuality"] as? String) ?? (profile?["defaultQuality"] as? String)
    let defaultId = declared?.trimmingCharacters(in: .whitespacesAndNewlines)
    let selectable = tiers.filter { $0.available && $0.selectable }
    let supportsSwitch = (dict["supportsQualitySwitch"] as? Bool) ?? (profile?["supportsQualitySwitch"] as? Bool) ?? true
    return TrackQualitiesResult(
        sourceId: sourceId,
        sourceName: sourceName,
        supportsQualitySwitch: supportsSwitch,
        defaultQuality: selectable.first(where: { $0.id == defaultId })?.id ?? selectable.first?.id,
        qualities: tiers
    )
}
