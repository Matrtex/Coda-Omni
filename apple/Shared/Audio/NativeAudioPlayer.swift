// Apple 端原生 AVPlayer 音频管线、队列状态机、封面四色流光取色、评论、歌词偏移、睡眠定时与跨端同步。

import AVFoundation
import Foundation
import MediaPlayer
import SwiftUI

@MainActor
public final class NativeAudioPlayer: ObservableObject {
    @Published public private(set) var currentSong: SongModel?
    @Published public private(set) var queue: [SongModel] = []
    @Published public private(set) var cursor = -1
    @Published public private(set) var isPlaying = false
    @Published public private(set) var positionMs = 0
    @Published public private(set) var durationMs = 0
    @Published public private(set) var qualityLabel = "标准"
    @Published public private(set) var lyrics: [LyricLineModel] = []
    @Published public private(set) var comments: [CommentItemModel] = []
    @Published public private(set) var fluidPalette: ArtworkFluidPalette = .fallback
    @Published public var lyricOffsetMs = 0
    @Published public var loopMode: LoopMode = .repeatAll
    @Published public private(set) var sleepMinutesLeft = 0
    @Published public private(set) var favorites: [SongModel] = []
    @Published public private(set) var history: [ListeningRecordModel] = []
    @Published public var statusText = "纯净宿主就绪 · 可导入本地离线音频或连接自托管 Bridge"

    public let bridge = BridgeClient()

    private let player = AVPlayer()
    private var timeObserver: Any?
    private var endObserver: NSObjectProtocol?
    private var sleepTask: Task<Void, Never>?
    private var sessionStartDate: Date?

    private static let favoritesKey = "coda_omni_apple_favorites"
    private static let historyKey = "coda_omni_apple_history"

    public var report: ListeningReportModel {
        ListeningReportModel.build(from: history)
    }

    public init() {
        loadPersistedLibrary()
        configureAudioSession()
        configureRemoteCommands()

        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.2, preferredTimescale: 600),
            queue: .main
        ) { [weak self] time in
            guard let self else { return }
            Task { @MainActor in
                self.positionMs = max(0, Int(time.seconds * 1000))
                if let dur = self.player.currentItem?.duration.seconds, dur.isFinite, dur > 0 {
                    self.durationMs = Int(dur * 1000)
                }
            }
        }

        endObserver = NotificationCenter.default.addObserver(
            forName: .AVPlayerItemDidPlayToEndTime,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                self?.playNext(manual: false)
            }
        }
    }

    public func playTracks(_ songs: [SongModel], startIndex: Int = 0) {
        guard !songs.isEmpty else { return }
        flushListeningRecord()
        queue = songs
        cursor = max(0, min(startIndex, songs.count - 1))
        Task { await loadCurrent() }
    }

    public func enqueueNext(_ song: SongModel) {
        var nextQueue = queue.filter { $0.songKey != song.songKey }
        let insertIndex = cursor >= 0 ? min(cursor + 1, nextQueue.count) : 0
        nextQueue.insert(song, at: insertIndex)
        queue = nextQueue
        statusText = "已加入下一首：\(song.title)"
    }

    public func applyDemoShowcase(songs: [SongModel]) {
        guard let first = songs.first else { return }
        queue = songs
        cursor = 0
        currentSong = first
        durationMs = first.durationMs
        positionMs = 22_800
        isPlaying = true
        qualityLabel = "母带 · 24bit"
        lyrics = ShowcaseSeed.demoYrcLyrics()
        comments = ShowcaseSeed.demoComments()
        favorites = Array(songs.prefix(3))
        history = songs.enumerated().map { idx, song in
            ListeningRecordModel(song: song, playedAt: Date().addingTimeInterval(Double(-idx * 1800)), listenedMs: 185_000 + idx * 12_000)
        }
        fluidPalette = ArtworkFluidPalette(
            primary: SwiftUI.Color(red: 0.72, green: 0.16, blue: 0.38),
            secondary: SwiftUI.Color(red: 0.34, green: 0.18, blue: 0.68),
            accent: SwiftUI.Color(red: 1.0, green: 0.34, blue: 0.48),
            deep: SwiftUI.Color(red: 0.08, green: 0.09, blue: 0.18)
        )
        statusText = "演示模式 · 正在播放 \(first.title)"
    }

    public func togglePlayPause() {
        guard currentSong != nil else { return }
        if isPlaying {
            player.pause()
            isPlaying = false
        } else {
            player.play()
            isPlaying = true
        }
        updateNowPlayingInfo()
    }

    public func playNext(manual: Bool = true) {
        guard !queue.isEmpty else { return }
        flushListeningRecord()
        if loopMode == .repeatOne && !manual {
            seek(toMs: 0)
            player.play()
            isPlaying = true
            return
        }
        if loopMode == .shuffle && queue.count > 1 {
            var next = Int.random(in: 0..<queue.count)
            if next == cursor { next = (cursor + 1) % queue.count }
            cursor = next
        } else if cursor + 1 < queue.count {
            cursor += 1
        } else if loopMode == .repeatAll || loopMode == .repeatOne {
            cursor = 0
        } else {
            isPlaying = false
            return
        }
        Task { await loadCurrent() }
    }

    public func playPrevious() {
        guard !queue.isEmpty else { return }
        flushListeningRecord()
        cursor = cursor > 0 ? cursor - 1 : queue.count - 1
        Task { await loadCurrent() }
    }

    public func seek(toMs ms: Int) {
        let clamped = max(0, ms)
        let target = CMTime(seconds: Double(clamped) / 1000.0, preferredTimescale: 600)
        player.seek(to: target)
        positionMs = clamped
        updateNowPlayingInfo()
    }

    public func adjustLyricOffset(deltaMs: Int) {
        lyricOffsetMs += deltaMs
    }

    public func cycleLoopMode() {
        loopMode = loopMode.next()
        statusText = "播放模式：\(loopMode.displayName)"
    }

    public func setSleepTimer(minutes: Int) {
        sleepTask?.cancel()
        sleepTask = nil
        sleepMinutesLeft = max(0, minutes)
        guard sleepMinutesLeft > 0 else {
            statusText = "已关闭睡眠定时"
            return
        }
        statusText = "已设置 \(sleepMinutesLeft) 分钟后自动暂停"
        sleepTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(minutes) * 60_000_000_000)
            guard !Task.isCancelled else { return }
            await MainActor.run {
                if self?.isPlaying == true {
                    self?.togglePlayPause()
                }
                self?.sleepMinutesLeft = 0
                self?.statusText = "睡眠定时结束，已暂停播放"
            }
        }
    }

    public func isFavorite(_ song: SongModel?) -> Bool {
        guard let song else { return false }
        return favorites.contains { $0.songKey == song.songKey }
    }

    public func toggleFavorite(_ song: SongModel? = nil) {
        guard let target = song ?? currentSong else { return }
        if isFavorite(target) {
            favorites.removeAll { $0.songKey == target.songKey }
            statusText = "已取消喜欢：\(target.title)"
        } else {
            favorites.insert(target, at: 0)
            statusText = "已加入我喜欢：\(target.title)"
        }
        persistLibrary()
    }

    public func pushCloudSync() async -> Bool {
        let ok = await bridge.pushSyncSnapshot(likedSongs: favorites)
        statusText = ok ? "已同步 \(favorites.count) 首喜欢曲目至 Bridge" : "推送跨端同步失败"
        return ok
    }

    public func pullCloudSync() async -> Int {
        let pulled = await bridge.pullSyncLikedSongs()
        guard !pulled.isEmpty else {
            statusText = "云端快照暂无可合并的喜欢曲目"
            return 0
        }
        let existingKeys = Set(favorites.map { $0.songKey })
        let added = pulled.filter { !existingKeys.contains($0.songKey) }
        favorites.insert(contentsOf: added, at: 0)
        persistLibrary()
        statusText = "已从跨端快照合并 \(added.count) 首喜欢曲目"
        return added.count
    }

    private func loadCurrent() async {
        guard cursor >= 0, cursor < queue.count else { return }
        let song = queue[cursor]
        currentSong = song
        positionMs = 0
        durationMs = song.durationMs
        lyrics = []
        comments = []
        fluidPalette = ArtworkFluidPalette.seeded(for: song.songKey)
        sessionStartDate = Date()

        Task { await loadPalette(for: song) }

        if let localUrl = song.localFileUrl {
            qualityLabel = "无损 · 本地离线"
            player.replaceCurrentItem(with: AVPlayerItem(url: localUrl))
            player.play()
            isPlaying = true
            statusText = "正在播放本地曲目：\(song.title)"

            let lrcUrl = localUrl.deletingPathExtension().appendingPathExtension("lrc")
            if let rawLrc = try? String(contentsOf: lrcUrl, encoding: .utf8) {
                lyrics = LyricParser.parseLrc(rawLrc)
            }
            updateNowPlayingInfo()
            return
        }

        if let resolved = await bridge.resolveAudio(song: song), let streamUrl = URL(string: resolved.url) {
            qualityLabel = resolved.qualityLabel
            player.replaceCurrentItem(with: AVPlayerItem(url: streamUrl))
            player.play()
            isPlaying = true
            statusText = "正在播放：\(song.title) · \(resolved.qualityLabel)"
            updateNowPlayingInfo()

            let (lrc, trans, roman) = await bridge.resolveLyrics(song: song)
            if let lrc, !lrc.isEmpty {
                lyrics = LyricParser.parseLrc(lrc, translationLrc: trans, romanizationLrc: roman)
            }
            comments = await bridge.fetchComments(song: song)
        } else {
            isPlaying = false
            statusText = "未能解析音频流：\(song.title)"
        }
    }

    private func loadPalette(for song: SongModel) async {
        guard let coverStr = song.coverUrl, let url = URL(string: coverStr) else { return }
        do {
            let (data, _) = try await URLSession.shared.data(from: url)
            if let extracted = ArtworkFluidPalette.extract(fromImageData: data), currentSong?.songKey == song.songKey {
                fluidPalette = extracted
            }
        } catch {
            // 保留种子色板
        }
    }

    private func flushListeningRecord() {
        guard let song = currentSong, let started = sessionStartDate else { return }
        sessionStartDate = nil
        let elapsedMs = Int(Date().timeIntervalSince(started) * 1000)
        guard elapsedMs >= 3000 else { return }
        history.insert(ListeningRecordModel(song: song, playedAt: Date(), listenedMs: elapsedMs), at: 0)
        if history.count > 100 {
            history = Array(history.prefix(100))
        }
        persistLibrary()
    }

    private func loadPersistedLibrary() {
        if let favData = UserDefaults.standard.data(forKey: Self.favoritesKey),
           let decoded = try? JSONDecoder().decode([SongModel].self, from: favData) {
            favorites = decoded
        }
        if let hisData = UserDefaults.standard.data(forKey: Self.historyKey),
           let decoded = try? JSONDecoder().decode([ListeningRecordModel].self, from: hisData) {
            history = decoded
        }
    }

    private func persistLibrary() {
        if let favData = try? JSONEncoder().encode(favorites) {
            UserDefaults.standard.set(favData, forKey: Self.favoritesKey)
        }
        if let hisData = try? JSONEncoder().encode(history) {
            UserDefaults.standard.set(hisData, forKey: Self.historyKey)
        }
    }

    private func configureAudioSession() {
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .default)
        try? session.setActive(true)
        #endif
    }

    private func configureRemoteCommands() {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.togglePlayPause() }
            return .success
        }
        center.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.togglePlayPause() }
            return .success
        }
        center.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.playNext(manual: true) }
            return .success
        }
        center.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.playPrevious() }
            return .success
        }
    }

    private func updateNowPlayingInfo() {
        guard let song = currentSong else { return }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [
            MPMediaItemPropertyTitle: song.title,
            MPMediaItemPropertyArtist: song.artistText,
            MPMediaItemPropertyPlaybackDuration: Double(durationMs) / 1000.0,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(positionMs) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? 1.0 : 0.0,
        ]
    }
}
