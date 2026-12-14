// Apple 端原生 AVPlayer 音频管线、队列状态机与 MPNowPlayingInfoCenter 锁屏/线控集成。

import AVFoundation
import Foundation
import MediaPlayer

@MainActor
public final class NativeAudioPlayer: ObservableObject {
    @Published public private(set) var currentSong: SongModel?
    @Published public private(set) var isPlaying = false
    @Published public private(set) var positionMs = 0
    @Published public private(set) var durationMs = 0
    @Published public private(set) var qualityLabel = "标准"
    @Published public private(set) var lyrics: [LyricLineModel] = []
    @Published public var loopMode: LoopMode = .repeatAll

    private let player = AVPlayer()
    private var queue: [SongModel] = []
    private var cursor = -1
    private var timeObserver: Any?

    public init() {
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
    }

    public func playTracks(_ songs: [SongModel], startIndex: Int = 0) {
        guard !songs.isEmpty else { return }
        queue = songs
        cursor = max(0, min(startIndex, songs.count - 1))
        loadCurrent()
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
        if loopMode == .repeatOne && !manual {
            seek(toMs: 0)
            player.play()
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
        loadCurrent()
    }

    public func playPrevious() {
        guard !queue.isEmpty else { return }
        cursor = cursor > 0 ? cursor - 1 : queue.count - 1
        loadCurrent()
    }

    public func seek(toMs ms: Int) {
        let target = CMTime(seconds: Double(max(0, ms)) / 1000.0, preferredTimescale: 600)
        player.seek(to: target)
        positionMs = max(0, ms)
    }

    private func loadCurrent() {
        guard cursor >= 0, cursor < queue.count else { return }
        let song = queue[cursor]
        currentSong = song
        positionMs = 0
        durationMs = song.durationMs

        guard let url = song.localFileUrl else { return }
        qualityLabel = "无损 · 本地离线"
        player.replaceCurrentItem(with: AVPlayerItem(url: url))
        player.play()
        isPlaying = true

        let lrcUrl = url.deletingPathExtension().appendingPathExtension("lrc")
        if let rawLrc = try? String(contentsOf: lrcUrl, encoding: .utf8) {
            lyrics = LyricParser.parseLrc(rawLrc)
        } else {
            lyrics = []
        }
        updateNowPlayingInfo()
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
