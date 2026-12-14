// Apple 全端共享音乐领域模型、统一音质格式化与开放跨端同步结构（干净室实现）。

import Foundation

public struct SongModel: Identifiable, Codable, Equatable, Hashable {
    public let id: String
    public let sourceId: String
    public let title: String
    public let artistText: String
    public let albumName: String
    public let durationMs: Int
    public let coverUrl: String?
    public let localFileUrl: URL?

    public var songKey: String { "\(sourceId):\(id)" }

    public init(
        id: String,
        sourceId: String = "local",
        title: String,
        artistText: String = "未知歌手",
        albumName: String = "",
        durationMs: Int = 0,
        coverUrl: String? = nil,
        localFileUrl: URL? = nil
    ) {
        self.id = id
        self.sourceId = sourceId
        self.title = title
        self.artistText = artistText
        self.albumName = albumName
        self.durationMs = durationMs
        self.coverUrl = coverUrl
        self.localFileUrl = localFileUrl
    }
}

public struct LyricLineModel: Identifiable, Equatable {
    public let id: String
    public let startMs: Int
    public let endMs: Int
    public let text: String
    public let translation: String?
}

public enum LoopMode: String, CaseIterable, Codable {
    case repeatAll
    case shuffle
    case repeatOne
    case sequence
}

public enum MusicFormatters {
    private static let qualityNames: [String: String] = [
        "standard": "标准",
        "higher": "较高",
        "exhigh": "极高",
        "lossless": "无损",
        "hires": "Hi-Res",
        "jyeffect": "高清臻音",
        "sky": "全景声",
        "jymaster": "母带",
    ]

    public static func formatDuration(ms: Int) -> String {
        guard ms > 0 else { return "0:00" }
        let totalSec = ms / 1000
        let hours = totalSec / 3600
        let minutes = (totalSec % 3600) / 60
        let seconds = totalSec % 60
        if hours > 0 {
            return String(format: "%d:%02d:%02d", hours, minutes, seconds)
        }
        return String(format: "%d:%02d", minutes, seconds)
    }

    public static func formatQualityLabel(quality: String, bitrate: Double? = nil) -> String {
        let baseName = qualityNames[quality.lowercased()] ?? quality
        guard let br = bitrate, br > 0 else { return baseName }
        let kbps = br > 10000 ? br / 1000.0 : br
        let rounded = (kbps * 10).rounded() / 10
        let text = rounded.truncatingRemainder(dividingBy: 1) == 0
            ? String(Int(rounded))
            : String(format: "%.1f", rounded)
        return "\(baseName) · \(text) kbps"
    }
}
