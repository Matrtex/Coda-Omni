// Apple 全端共享音乐领域模型、插件摘要、听歌报告与统一音质格式化（干净室实现）。

import Foundation

public struct SongModel: Identifiable, Codable, Equatable, Hashable {
    public let id: String
    public let sourceId: String
    public let title: String
    public let artistText: String
    public let albumName: String
    public let durationMs: Int
    public let coverUrl: String?
    public let audioUrl: String?
    public let localFileUrl: URL?
    public let quality: String?

    public var songKey: String { "\(sourceId):\(id)" }

    public init(
        id: String,
        sourceId: String = "local",
        title: String,
        artistText: String = "未知歌手",
        albumName: String = "",
        durationMs: Int = 0,
        coverUrl: String? = nil,
        audioUrl: String? = nil,
        localFileUrl: URL? = nil,
        quality: String? = nil
    ) {
        self.id = id
        self.sourceId = sourceId
        self.title = title
        self.artistText = artistText
        self.albumName = albumName
        self.durationMs = durationMs
        self.coverUrl = coverUrl
        self.audioUrl = audioUrl
        self.localFileUrl = localFileUrl
        self.quality = quality
    }
}

public struct PluginSummaryModel: Identifiable, Codable, Equatable {
    public let id: String
    public let name: String
    public let version: String
    public let mode: String
    public let active: Bool

    public init(id: String, name: String, version: String, mode: String = "coda", active: Bool = true) {
        self.id = id
        self.name = name
        self.version = version
        self.mode = mode
        self.active = active
    }
}

public struct LyricLineModel: Identifiable, Equatable {
    public let id: String
    public let startMs: Int
    public let endMs: Int
    public let text: String
    public let translation: String?

    public init(id: String, startMs: Int, endMs: Int, text: String, translation: String? = nil) {
        self.id = id
        self.startMs = startMs
        self.endMs = endMs
        self.text = text
        self.translation = translation
    }
}

public struct ListeningRecordModel: Identifiable, Codable, Equatable {
    public let id: String
    public let song: SongModel
    public let playedAt: Date
    public let listenedMs: Int

    public init(id: String = UUID().uuidString, song: SongModel, playedAt: Date = Date(), listenedMs: Int) {
        self.id = id
        self.song = song
        self.playedAt = playedAt
        self.listenedMs = listenedMs
    }
}

public struct ListeningReportModel: Equatable {
    public let totalPlays: Int
    public let totalMinutes: Int
    public let uniqueSongs: Int
    public let topArtist: String
    public let peakHour: Int

    public static func build(from records: [ListeningRecordModel]) -> ListeningReportModel {
        let totalPlays = records.count
        let totalMs = records.reduce(0) { $0 + max(0, $1.listenedMs) }
        let uniqueSongs = Set(records.map { $0.song.songKey }).count

        var artistCount: [String: Int] = [:]
        var hourCount: [Int: Int] = [:]
        let cal = Calendar.current
        for rec in records {
            artistCount[rec.song.artistText, default: 0] += 1
            let hour = cal.component(.hour, from: rec.playedAt)
            hourCount[hour, default: 0] += 1
        }
        let topArtist = artistCount.max { $0.value < $1.value }?.key ?? "暂无"
        let peakHour = hourCount.max { $0.value < $1.value }?.key ?? 21

        return ListeningReportModel(
            totalPlays: totalPlays,
            totalMinutes: totalMs / 60_000,
            uniqueSongs: uniqueSongs,
            topArtist: topArtist,
            peakHour: peakHour
        )
    }
}

public enum LoopMode: String, CaseIterable, Codable {
    case repeatAll
    case shuffle
    case repeatOne
    case sequence

    public var displayName: String {
        switch self {
        case .repeatAll: return "列表循环"
        case .shuffle: return "随机播放"
        case .repeatOne: return "单曲循环"
        case .sequence: return "顺序播放"
        }
    }

    public var symbolName: String {
        switch self {
        case .repeatAll: return "repeat"
        case .shuffle: return "shuffle"
        case .repeatOne: return "repeat.1"
        case .sequence: return "text.line.first.and.arrowtriangle.forward"
        }
    }

    public func next() -> LoopMode {
        let all = LoopMode.allCases
        let idx = all.firstIndex(of: self) ?? 0
        return all[(idx + 1) % all.count]
    }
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
