// Apple 全端共享音乐领域模型、评论模型、跨端同步快照、听歌报告与统一音质格式化（干净室实现）。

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

public struct CommentItemModel: Identifiable, Equatable {
    public let id: String
    public let nickname: String
    public let avatarUrl: String?
    public let timeLabel: String
    public let content: String
    public let likedCount: Int

    public init(
        id: String,
        nickname: String,
        content: String,
        likedCount: Int = 0,
        avatarUrl: String? = nil,
        timeLabel: String = ""
    ) {
        self.id = id
        self.nickname = nickname
        self.avatarUrl = avatarUrl
        self.timeLabel = timeLabel
        self.content = content
        self.likedCount = likedCount
    }
}

/// 正在播放页 6 档统一音质档位定义（与 Windows 旗舰版严格 1:1 对齐）。
public struct AudioQualityTier: Identifiable, Equatable {
    public let id: String
    public let title: String
    public let badge: String

    public init(id: String, title: String, badge: String) {
        self.id = id
        self.title = title
        self.badge = badge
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

/// 跨平台推荐歌单与个人同步歌单摘要模型（支持每日专属推荐优先置顶）。
public struct PlaylistSummaryModel: Identifiable, Codable, Equatable, Hashable {
    public let id: String
    public let sourceId: String
    public let sourceName: String
    public let name: String
    public let coverUrl: String?
    public let copywriter: String
    public let trackCount: Int
    public let isPersonalized: Bool

    public var playlistKey: String { "\(sourceId):\(id)" }

    public var subtitleText: String {
        if !copywriter.isEmpty { return copywriter }
        if trackCount > 0 { return "\(trackCount) 首 · \(sourceName)" }
        return sourceName
    }

    public init(
        id: String,
        sourceId: String,
        sourceName: String = "",
        name: String,
        coverUrl: String? = nil,
        copywriter: String = "",
        trackCount: Int = 0,
        isPersonalized: Bool = false
    ) {
        self.id = id
        self.sourceId = sourceId
        self.sourceName = sourceName.isEmpty ? sourceId : sourceName
        self.name = name
        self.coverUrl = coverUrl
        self.copywriter = copywriter
        self.trackCount = trackCount
        self.isPersonalized = isPersonalized
    }
}

/// 跨平台新碟唱片与发现专辑摘要模型。
public struct AlbumSummaryModel: Identifiable, Codable, Equatable, Hashable {
    public let id: String
    public let sourceId: String
    public let name: String
    public let artistName: String
    public let coverUrl: String?
    public let publishDate: String
    public let trackCount: Int

    public var albumKey: String { "\(sourceId):\(id)" }

    public var subtitleText: String {
        if !publishDate.isEmpty { return "\(artistName) · \(publishDate)" }
        if trackCount > 0 { return "\(artistName) · \(trackCount) 首" }
        return artistName
    }

    public init(
        id: String,
        sourceId: String,
        name: String,
        artistName: String = "未知歌手",
        coverUrl: String? = nil,
        publishDate: String = "",
        trackCount: Int = 0
    ) {
        self.id = id
        self.sourceId = sourceId
        self.name = name
        self.artistName = artistName.isEmpty ? "未知歌手" : artistName
        self.coverUrl = coverUrl
        self.publishDate = publishDate
        self.trackCount = trackCount
    }
}

/// 首页聚合推荐完整数据包（精选歌曲、专属/推荐歌单与新碟唱片）。
public struct RecommendBundleModel: Equatable {
    public let tracks: [SongModel]
    public let playlists: [PlaylistSummaryModel]
    public let albums: [AlbumSummaryModel]

    public static let empty = RecommendBundleModel(tracks: [], playlists: [], albums: [])

    public init(
        tracks: [SongModel],
        playlists: [PlaylistSummaryModel],
        albums: [AlbumSummaryModel]
    ) {
        self.tracks = tracks
        self.playlists = playlists
        self.albums = albums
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

    /// 紧凑格式化歌曲真实评论总数（0 返回空串，999 以上显示 999+，万级显示如 2.2万，十万及以上显示 10万+）。
    public static func formatCommentCountCompact(total: Int) -> String {
        guard total > 0 else { return "" }
        if total >= 100_000 { return "10万+" }
        if total >= 10_000 {
            let scaled = (Double(total) / 10_000.0 * 10.0).rounded() / 10.0
            let text = scaled.truncatingRemainder(dividingBy: 1) == 0
                ? String(Int(scaled))
                : String(format: "%.1f", scaled)
            return "\(text)万"
        }
        if total > 999 { return "999+" }
        return "\(total)"
    }
}
