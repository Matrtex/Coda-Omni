// watchOS 纯原生 SwiftUI 伴侣端：接入真实 AVPlayer 音频播放、Bridge 同步、LRC 实时歌词滚动与数码表冠控音量。

import AVFoundation
import SwiftUI

@main
struct CodaOmniWatchApp: App {
    var body: some Scene {
        WindowGroup {
            WatchPlayerRootView()
        }
    }
}

@MainActor
private final class WatchAudioController: ObservableObject {
    @Published var tracks: [SongModel] = []
    @Published var cursor = -1
    @Published var isPlaying = false
    @Published var lyricLines: [LyricLineModel] = []
    @Published var lyricPreview = "点击同步连接自托管 Bridge"
    @Published var volume = 0.8

    private let bridge = BridgeClient()
    private let player = AVPlayer()
    private var timeObserver: Any?

    var currentTrack: SongModel? {
        guard cursor >= 0, cursor < tracks.count else { return nil }
        return tracks[cursor]
    }

    init() {
        timeObserver = player.addPeriodicTimeObserver(
            forInterval: CMTime(seconds: 0.4, preferredTimescale: 600),
            queue: .main
        ) { [weak self] time in
            guard let self else { return }
            let posMs = Int(time.seconds * 1000)
            Task { @MainActor in
                if !self.lyricLines.isEmpty {
                    let idx = LyricParser.findActiveIndex(lines: self.lyricLines, positionMs: posMs)
                    if idx >= 0 && idx < self.lyricLines.count {
                        self.lyricPreview = self.lyricLines[idx].text
                    }
                }
            }
        }
    }

    func applyVolume(_ v: Double) {
        volume = min(max(v, 0.0), 1.0)
        player.volume = Float(volume)
    }

    func syncFromBridge() async {
        let ok = await bridge.checkHealth()
        guard ok else {
            lyricPreview = "离线腕表模式"
            return
        }
        let fetched = await bridge.fetchRecommend()
        tracks = fetched
        cursor = fetched.isEmpty ? -1 : 0
        lyricPreview = fetched.isEmpty ? "已连 Bridge · 暂无推荐" : "已同步 \(fetched.count) 首曲目"
    }

    func togglePlay() {
        if currentTrack == nil && !tracks.isEmpty {
            cursor = 0
            Task { await playCurrent() }
            return
        }
        if player.currentItem == nil, currentTrack != nil {
            Task { await playCurrent() }
            return
        }
        if isPlaying {
            player.pause()
            isPlaying = false
        } else {
            player.play()
            isPlaying = true
        }
    }

    func playNext() {
        guard !tracks.isEmpty else { return }
        cursor = (cursor + 1) % tracks.count
        Task { await playCurrent() }
    }

    func playPrevious() {
        guard !tracks.isEmpty else { return }
        cursor = cursor > 0 ? cursor - 1 : tracks.count - 1
        Task { await playCurrent() }
    }

    private func playCurrent() async {
        guard let song = currentTrack else { return }
        lyricPreview = "正在解析音源..."
        guard let resolved = await bridge.resolveAudio(song: song), let streamUrl = URL(string: resolved.url) else {
            isPlaying = false
            lyricPreview = "未能获取可用流地址"
            return
        }
        player.replaceCurrentItem(with: AVPlayerItem(url: streamUrl))
        player.volume = Float(volume)
        player.play()
        isPlaying = true
        lyricPreview = "\(song.artistText) · \(resolved.qualityLabel)"

        let (lrc, trans, roman) = await bridge.resolveLyrics(song: song)
        if let lrc, !lrc.isEmpty {
            lyricLines = LyricParser.parseLrc(lrc, translationLrc: trans, romanizationLrc: roman)
        } else {
            lyricLines = []
        }
    }
}

private struct WatchPlayerRootView: View {
    @StateObject private var ctrl = WatchAudioController()
    @State private var crownVolume = 0.8

    var body: some View {
        VStack(spacing: 6) {
            Text("Coda-Omni")
                .font(.caption2.weight(.semibold))
                .foregroundColor(Color(red: 0.988, green: 0.235, blue: 0.267))

            Text(ctrl.currentTrack?.title ?? "未在播放")
                .font(.headline)
                .lineLimit(1)

            Text(ctrl.lyricPreview)
                .font(.caption2)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
                .lineLimit(2)

            HStack(spacing: 10) {
                Button(action: { ctrl.playPrevious() }) {
                    Image(systemName: "backward.fill")
                }
                Button(action: { ctrl.togglePlay() }) {
                    Image(systemName: ctrl.isPlaying ? "pause.fill" : "play.fill")
                }
                .tint(Color(red: 0.988, green: 0.235, blue: 0.267))
                Button(action: { ctrl.playNext() }) {
                    Image(systemName: "forward.fill")
                }
            }
            .padding(.top, 2)

            HStack {
                Text("音量 \(Int(crownVolume * 100))%")
                    .font(.caption2.monospacedDigit())
                    .foregroundColor(.secondary)
                Spacer()
                Button("同步") {
                    Task { await ctrl.syncFromBridge() }
                }
                .font(.caption2)
            }
        }
        .focusable()
        .digitalCrownRotation(
            $crownVolume,
            from: 0.0,
            through: 1.0,
            by: 0.05,
            sensitivity: .medium,
            isContinuous: false,
            isHapticFeedbackEnabled: true
        )
        .onChange(of: crownVolume) { newVal in
            ctrl.applyVolume(newVal)
        }
        .padding(.horizontal, 6)
        .onAppear {
            let args = ProcessInfo.processInfo.arguments
            if args.contains("-DEMO_SHOWCASE") {
                ctrl.tracks = [
                    SongModel(id: "w1", sourceId: "local", title: "极光漫步 (Aurora Walk)", artistText: "Linnea", durationMs: 224_000, quality: "lossless"),
                    SongModel(id: "w2", sourceId: "local", title: "玻璃海湾 (Glass Cove)", artistText: "Coda Synth Lab", durationMs: 198_000, quality: "lossless"),
                ]
                let second = args.contains("-DEMO_WATCH_TRACK2")
                ctrl.cursor = second ? 1 : 0
                ctrl.isPlaying = true
                ctrl.lyricPreview = second ? "玻璃折射微光 · 无损音质" : "让每一段旋律 · 跨越所有边界"
            } else {
                Task { await ctrl.syncFromBridge() }
            }
        }
    }
}
