// Apple 全端动态音质档位与单曲音质能力目录模型及 JSON 解析工具。

import Foundation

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

    public static let allTiers: [AudioQualityTier] = [
        AudioQualityTier(id: "jymaster", title: "超清母带", badge: "Master"),
        AudioQualityTier(id: "hires", title: "Hi-Res 臻音", badge: "24bit"),
        AudioQualityTier(id: "lossless", title: "无损音质", badge: "FLAC"),
        AudioQualityTier(id: "exhigh", title: "极高音质", badge: "320k"),
        AudioQualityTier(id: "higher", title: "较高音质", badge: "192k"),
        AudioQualityTier(id: "standard", title: "标准音质", badge: "128k"),
    ]
}

/// 单曲可用音质能力查询结果。
public struct TrackQualitiesResult: Equatable, Sendable {
    public let sourceId: String
    public let sourceName: String
    public let supportsQualitySwitch: Bool
    public let defaultQuality: String?
    public let qualities: [AudioQualityTier]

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

func parseTrackQualitiesDict(
    _ dict: [String: Any],
    fallbackSourceId: String,
    fallbackSourceName: String = ""
) -> TrackQualitiesResult {
    let rows = (dict["qualities"] as? [[String: Any]]) ?? (dict["items"] as? [[String: Any]]) ?? []
    let tiers = rows.compactMap(parseTrackQualityTier)
    let sourceId = ((dict["sourceId"] as? String) ?? "").isEmpty ? fallbackSourceId : ((dict["sourceId"] as? String) ?? fallbackSourceId)
    let sourceName = ((dict["sourceName"] as? String) ?? "").isEmpty ? fallbackSourceName : ((dict["sourceName"] as? String) ?? fallbackSourceName)
    let defaultQuality = (dict["defaultQuality"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
    let supportsSwitch = (dict["supportsQualitySwitch"] as? Bool) ?? (tiers.filter { $0.available && $0.selectable }.count > 1)
    return TrackQualitiesResult(
        sourceId: sourceId,
        sourceName: sourceName,
        supportsQualitySwitch: supportsSwitch,
        defaultQuality: (defaultQuality?.isEmpty ?? true) ? nil : defaultQuality,
        qualities: tiers
    )
}
