// Apple 端原生 AVPlayer 音频管线、队列状态机、封面四色流光取色、评论、歌词偏移、睡眠定时与跨端同步。

import AVFoundation
import Foundation
import MediaPlayer
import SwiftUI

/// 全局居中 3 秒液态玻璃轻提示载荷。
public struct CodaToastPayload: Equatable {
    public let id: UUID
    public let message: String
    public init(id: UUID = UUID(), message: String) { self.id = id; self.message = message }
}

@MainActor
public final class NativeAudioPlayer: ObservableObject {
    public static let preferredQualityStorageKey = "coda_preferred_quality"

    @Published public private(set) var currentSong: SongModel?
    @Published public private(set) var queue: [SongModel] = []
    @Published public private(set) var cursor = -1
    @Published public private(set) var isPlaying = false
    @Published public private(set) var positionMs = 0
    @Published public private(set) var durationMs = 0
    @Published public private(set) var qualityLabel = "标准"
    @Published public private(set) var preferredQuality: String
    @Published public private(set) var lyrics: [LyricLineModel] = []
    @Published public private(set) var comments: [CommentItemModel] = []
    @Published public private(set) var commentTotalCount = 0
    @Published public private(set) var commentSort = "hot"
    @Published public private(set) var isLoadingComments = false
    @Published public private(set) var fluidPalette: ArtworkFluidPalette = .fallback
    @Published public var lyricOffsetMs = 0
    @Published public var loopMode: LoopMode = .repeatAll
    @Published public private(set) var sleepMinutesLeft = 0
    @Published public private(set) var favorites: [SongModel] = []
    @Published public private(set) var history: [ListeningRecordModel] = []
    @Published public private(set) var audioOutputDeviceName = "原生音频"
    @Published public var statusText = "纯原生就绪 · 可播本地音频或按需下载平台插件"
    @Published public private(set) var toastPayload: CodaToastPayload?

    public let bridge = BridgeClient()

    private let player = AVPlayer()
    private let mediaSession = SystemMediaSession()
    private let libraryStore = LocalLibraryStore()
    private var timeObserver: Any?
    private var endObserver: NSObjectProtocol?
    private var statusObservation: NSKeyValueObservation?
    private var currentArtwork: MPMediaItemArtwork?
    private var lastPublishedDurationMs = 0
    private var loadTask: Task<Void, Never>?
    private var sleepTask: Task<Void, Never>?
    private var sessionStartDate: Date?

    public var report: ListeningReportModel {
        ListeningReportModel.build(from: history)
    }

    public init() {
        let savedQuality = UserDefaults.standard.string(forKey: Self.preferredQualityStorageKey) ?? "lossless"
        preferredQuality = Self.normalizeQualityKey(savedQuality)
        favorites = libraryStore.loadFavorites()
        history = libraryStore.loadHistory()
        audioOutputDeviceName = mediaSession.currentAudioOutputName()
        mediaSession.configure(
            handlers: SystemMediaSession.CommandHandlers(
                onPlay: { [weak self] in self?.play() },
                onPause: { [weak self] in self?.pause() },
                onTogglePlayPause: { [weak self] in self?.togglePlayPause() },
                onNext: { [weak self] in self?.playNext(manual: true) },
                onPrevious: { [weak self] in self?.playPrevious() },
                onSeek: { [weak self] ms in self?.seek(toMs: ms) },
                onToggleLike: { [weak self] in self?.toggleFavorite() },
                onRouteChanged: { [weak self] name in self?.audioOutputDeviceName = name },
                isCurrentlyPlaying: { [weak self] in self?.isPlaying ?? false }
            )
        )

        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.05, preferredTimescale: 600),
            queue: .main
        ) { [weak self] time in
            guard let self else { return }
            Task { @MainActor in
                self.positionMs = max(0, Int(time.seconds * 1000))
                if let dur = self.player.currentItem?.duration.seconds, dur.isFinite, dur > 0 {
                    let nextDur = Int(dur * 1000)
                    self.durationMs = nextDur
                    if abs(nextDur - self.lastPublishedDurationMs) >= 1000 {
                        self.lastPublishedDurationMs = nextDur
                        self.publishNowPlaying()
                    }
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

        statusObservation = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
            Task { @MainActor [weak self] in
                guard let self, self.currentSong != nil else { return }
                self.publishNowPlaying()
            }
        }
    }

    public func playTracks(_ songs: [SongModel], startIndex: Int = 0) {
        guard !songs.isEmpty else { return }
        flushListeningRecord()
        queue = songs
        cursor = max(0, min(startIndex, songs.count - 1))
        scheduleLoadCurrent()
    }

    public func enqueueNext(_ song: SongModel) {
        var nextQueue = queue.filter { $0.songKey != song.songKey }
        let insertIndex = cursor >= 0 ? min(cursor + 1, nextQueue.count) : 0
        nextQueue.insert(song, at: insertIndex)
        queue = nextQueue
        statusText = "已加入下一首：\(song.title)"
        showToast("已设为下一首播放：\(song.title)")
    }

    /// 将曲目追加到当前待播队列末尾（若队列为空则直接开始播放）。
    public func addToQueue(_ song: SongModel) {
        if queue.isEmpty && currentSong == nil {
            playTracks([song], startIndex: 0)
            return
        }
        if queue.contains(where: { $0.songKey == song.songKey }) {
            showToast("该曲目已在播放列表中：\(song.title)")
            return
        }
        queue.append(song)
        statusText = "已加入播放列表：\(song.title)"
        showToast("已加入播放列表：\(song.title)")
    }

    /// 从待播队列移除指定索引曲目，并安全维护当前游标与播放态。
    public func removeFromQueue(at index: Int) {
        guard index >= 0, index < queue.count else { return }
        let removed = queue.remove(at: index)
        if queue.isEmpty {
            resetEmptyPlaybackState()
            statusText = "已从播放列表移除：\(removed.title)"
            showToast("已移除：\(removed.title)")
            return
        }
        if index < cursor {
            cursor -= 1
            publishNowPlaying()
        } else if index == cursor {
            cursor = min(cursor, queue.count - 1)
            scheduleLoadCurrent()
        } else {
            publishNowPlaying()
        }
        statusText = "已从播放列表移除：\(removed.title)"
        showToast("已移除：\(removed.title)")
    }

    /// 拖动排序待播队列中的曲目并精确保持当前播放游标（正在播放的歌曲不中断）。
    public func moveQueueItem(from fromIndex: Int, to toIndex: Int) {
        guard queue.indices.contains(fromIndex), queue.indices.contains(toIndex), fromIndex != toIndex else { return }
        let moved = queue.remove(at: fromIndex)
        queue.insert(moved, at: toIndex)
        if cursor == fromIndex { cursor = toIndex }
        else if fromIndex < cursor && toIndex >= cursor { cursor -= 1 }
        else if fromIndex > cursor && toIndex <= cursor { cursor += 1 }
        publishNowPlaying()
    }

    /// 一键清空待播队列并复位当前播放态。
    public func clearQueue() {
        guard !queue.isEmpty || currentSong != nil else { return }
        resetEmptyPlaybackState()
        statusText = "已清空播放列表"
        showToast("已清空播放列表")
    }

    /// 为当前曲目追加一条本地听歌笔记（即时展示在评论面板顶部）。
    public func addLocalCommentNote(_ content: String) {
        let trimmed = content.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let comps = Calendar.current.dateComponents([.year, .month, .day], from: Date())
        let dateText = (comps.year != nil && comps.month != nil && comps.day != nil)
            ? "\(comps.year!)年\(comps.month!)月\(comps.day!)日"
            : "刚刚"
        let item = CommentItemModel(
            id: "local-note-\(UUID().uuidString)",
            nickname: "我 · 听歌笔记",
            content: trimmed,
            likedCount: 1,
            avatarUrl: nil,
            timeLabel: dateText
        )
        comments.insert(item, at: 0)
        commentTotalCount += 1
        showToast("已记录此刻的听歌笔记")
    }

    private func resetEmptyPlaybackState() {
        loadTask?.cancel()
        loadTask = nil
        player.pause()
        player.replaceCurrentItem(with: nil)
        queue = []
        cursor = -1
        currentSong = nil
        isPlaying = false
        positionMs = 0
        durationMs = 0
        lyrics = []
        comments = []
        commentTotalCount = 0
        publishNowPlaying()
    }

    /// 触发全应用居中 3 秒液态玻璃轻提示。
    public func showToast(_ message: String) {
        let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        toastPayload = CodaToastPayload(message: trimmed)
    }

    public func clearToast(matching id: UUID) {
        if toastPayload?.id == id {
            toastPayload = nil
        }
    }

    /// 弹性切换播放音质：持久化优先音质，无感重解析当前曲目并保持精确时间戳无缝续播。
    public func switchQuality(to quality: String) async {
        let normalized = Self.normalizeQualityKey(quality)
        preferredQuality = normalized
        UserDefaults.standard.set(normalized, forKey: Self.preferredQualityStorageKey)

        guard let song = currentSong else {
            let label = MusicFormatters.formatQualityLabel(quality: normalized)
            statusText = "已将默认音质设为 \(label)"
            showToast("已将默认音质设为 \(label)")
            return
        }
        if song.localFileUrl != nil {
            showToast("本地无损音频将始终按原文件播放")
            return
        }
        if song.sourceId == "local-showcase" {
            qualityLabel = MusicFormatters.formatQualityLabel(quality: normalized)
            statusText = "已切换音质：\(qualityLabel)"
            showToast("已切换音质：\(qualityLabel)")
            return
        }

        let resumeMs = positionMs
        let wasPlaying = isPlaying
        guard let resolved = await bridge.resolveAudioFull(song: song, quality: normalized),
              let streamUrl = URL(string: resolved.url) else {
            let targetLabel = MusicFormatters.formatQualityLabel(quality: normalized)
            showToast("当前曲目暂不支持 \(targetLabel)")
            return
        }
        guard !Task.isCancelled, currentSong?.songKey == song.songKey else { return }

        qualityLabel = resolved.qualityLabel
        player.replaceCurrentItem(with: makePlayerItem(url: streamUrl, headers: resolved.headers))
        if resumeMs > 500 {
            let target = CMTime(seconds: Double(resumeMs) / 1000.0, preferredTimescale: 600)
            _ = await player.seek(to: target, toleranceBefore: .zero, toleranceAfter: .zero)
            positionMs = resumeMs
        }
        if wasPlaying {
            mediaSession.activateAudioSession()
            player.play()
            isPlaying = true
        } else {
            player.pause()
            isPlaying = false
        }
        statusText = "已切换音质：\(resolved.qualityLabel)"
        showToast("已切换音质：\(resolved.qualityLabel)")
        publishNowPlaying()
    }

    /// 切换歌曲评论排序（"hot" 热门 / "latest" 最新）并同步刷新真实总评论数。
    public func switchCommentSort(_ sort: String) async {
        let normalized = sort.lowercased() == "latest" ? "latest" : "hot"
        if commentSort == normalized && !comments.isEmpty { return }
        commentSort = normalized
        guard let song = currentSong else { return }
        if song.sourceId == "local-showcase" {
            let base = ShowcaseSeed.demoComments()
            comments = normalized == "latest" ? Array(base.reversed()) : base
            return
        }
        guard song.localFileUrl == nil else { return }
        await loadComments(for: song, sort: normalized)
    }

    private static func normalizeQualityKey(_ raw: String) -> String {
        let cleaned = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if cleaned.isEmpty { return "lossless" }
        return cleaned == "high" ? "exhigh" : cleaned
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
        commentTotalCount = 22_400
        commentSort = "hot"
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

    public func play() {
        guard currentSong != nil else {
            showToast("当前暂无正在播放的音乐，请先选择歌曲")
            return
        }
        mediaSession.activateAudioSession()
        player.play()
        isPlaying = true
        publishNowPlaying()
    }

    public func pause() {
        guard currentSong != nil else {
            showToast("当前暂无正在播放的音乐，请先选择歌曲")
            return
        }
        player.pause()
        isPlaying = false
        publishNowPlaying()
    }

    public func togglePlayPause() {
        guard currentSong != nil else {
            showToast("当前暂无正在播放的音乐，请先选择歌曲")
            return
        }
        if isPlaying { pause() } else { play() }
    }

    public func playNext(manual: Bool = true) {
        guard !queue.isEmpty else {
            if manual { showToast("当前暂无正在播放的音乐，请先选择歌曲") }
            return
        }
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
        scheduleLoadCurrent()
    }

    public func playPrevious() {
        guard !queue.isEmpty else {
            showToast("当前暂无正在播放的音乐，请先选择歌曲")
            return
        }
        flushListeningRecord()
        cursor = cursor > 0 ? cursor - 1 : queue.count - 1
        scheduleLoadCurrent()
    }

    public func seek(toMs ms: Int) {
        let clamped = max(0, ms)
        let target = CMTime(seconds: Double(clamped) / 1000.0, preferredTimescale: 600)
        player.seek(to: target)
        positionMs = clamped
        publishNowPlaying()
    }

    public func adjustLyricOffset(deltaMs: Int) {
        lyricOffsetMs += deltaMs
    }

    public func cycleLoopMode() {
        loopMode = loopMode.next()
        statusText = "播放模式：\(loopMode.displayName)"
        showToast("播放模式：\(loopMode.displayName)")
    }

    public func setSleepTimer(minutes: Int) {
        sleepTask?.cancel()
        sleepTask = nil
        sleepMinutesLeft = max(0, minutes)
        guard sleepMinutesLeft > 0 else {
            statusText = "已关闭睡眠定时"
            showToast("已关闭睡眠定时")
            return
        }
        statusText = "已设置 \(sleepMinutesLeft) 分钟后自动暂停"
        showToast("已设置 \(sleepMinutesLeft) 分钟后自动暂停")
        sleepTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(minutes) * 60_000_000_000)
            guard !Task.isCancelled else { return }
            await MainActor.run {
                if self?.isPlaying == true { self?.togglePlayPause() }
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
            showToast("已取消喜欢：\(target.title)")
        } else {
            favorites.insert(target, at: 0)
            statusText = "已加入我喜欢：\(target.title)"
            showToast("已加入我喜欢：\(target.title)")
        }
        libraryStore.save(favorites: favorites, history: history)
        publishNowPlaying()
    }

    @discardableResult
    public func mergeFavorites(_ incoming: [SongModel]) -> Int {
        let existingKeys = Set(favorites.map { $0.songKey })
        let added = incoming.filter { !existingKeys.contains($0.songKey) }
        guard !added.isEmpty else { return 0 }
        favorites.insert(contentsOf: added, at: 0)
        libraryStore.save(favorites: favorites, history: history)
        return added.count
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
        let addedCount = mergeFavorites(pulled)
        statusText = "已从跨端快照合并 \(addedCount) 首喜欢曲目"
        return addedCount
    }

    private func scheduleLoadCurrent() {
        loadTask?.cancel()
        loadTask = Task { await loadCurrent() }
    }

    private func loadCurrent() async {
        guard cursor >= 0, cursor < queue.count else { return }
        let song = queue[cursor]
        currentSong = song
        positionMs = 0
        durationMs = song.durationMs
        lastPublishedDurationMs = 0
        currentArtwork = nil
        lyrics = []
        comments = []
        commentTotalCount = 0
        fluidPalette = ArtworkFluidPalette.seeded(for: song.songKey)
        sessionStartDate = Date()

        mediaSession.activateAudioSession()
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
            publishNowPlaying()
            return
        }

        if let resolved = await bridge.resolveAudioFull(song: song, quality: preferredQuality), let streamUrl = URL(string: resolved.url) {
            guard !Task.isCancelled, currentSong?.songKey == song.songKey else { return }
            qualityLabel = resolved.qualityLabel
            player.replaceCurrentItem(with: makePlayerItem(url: streamUrl, headers: resolved.headers))
            player.play()
            isPlaying = true
            statusText = "正在播放：\(song.title) · \(resolved.qualityLabel)"
            publishNowPlaying()

            let (lrc, trans, roman) = await bridge.resolveLyrics(song: song)
            guard !Task.isCancelled, currentSong?.songKey == song.songKey else { return }
            if let lrc, !lrc.isEmpty {
                lyrics = LyricParser.parseLrc(lrc, translationLrc: trans, romanizationLrc: roman)
            }
            await loadComments(for: song, sort: commentSort)
        } else {
            guard !Task.isCancelled, currentSong?.songKey == song.songKey else { return }
            isPlaying = false
            statusText = "未能解析音频流：\(song.title)"
            showToast("未能解析音频流：\(song.title)")
        }
    }

    private func loadComments(for song: SongModel, sort: String) async {
        isLoadingComments = true
        defer { isLoadingComments = false }
        let (fetchedComments, total) = await bridge.fetchCommentsWithTotal(song: song, sort: sort)
        guard !Task.isCancelled, currentSong?.songKey == song.songKey else { return }
        comments = fetchedComments
        commentTotalCount = total
    }

    private func makePlayerItem(url: URL, headers: [String: String]) -> AVPlayerItem {
        guard !headers.isEmpty else { return AVPlayerItem(url: url) }
        let asset = AVURLAsset(url: url, options: ["AVURLAssetHTTPHeaderFieldsKey": headers])
        return AVPlayerItem(asset: asset)
    }

    private func loadPalette(for song: SongModel) async {
        guard let coverStr = song.coverUrl, let data = await MediaArtworkFetcher.fetchData(from: coverStr),
              currentSong?.songKey == song.songKey else { return }
        if let extracted = ArtworkFluidPalette.extract(fromImageData: data) { fluidPalette = extracted }
        if let artwork = mediaSession.makeArtwork(from: data) {
            currentArtwork = artwork
            publishNowPlaying()
        }
    }

    private func flushListeningRecord() {
        guard let song = currentSong, let started = sessionStartDate else { return }
        sessionStartDate = nil
        let elapsedMs = Int(Date().timeIntervalSince(started) * 1000)
        guard elapsedMs >= 3000 else { return }
        history.insert(ListeningRecordModel(song: song, playedAt: Date(), listenedMs: elapsedMs), at: 0)
        if history.count > 100 { history = Array(history.prefix(100)) }
        libraryStore.save(favorites: favorites, history: history)
        publishNowPlaying()
    }

    private func publishNowPlaying() {
        mediaSession.publishNowPlaying(
            song: currentSong, durationMs: durationMs, positionMs: positionMs,
            isPlaying: isPlaying, isFavorite: isFavorite(currentSong),
            cursor: cursor, queueCount: queue.count, artwork: currentArtwork
        )
    }
}
