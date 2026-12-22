// watchOS 纯原生 SwiftUI 伴侣端：流光表盘背景、AVPlayer 音频流播放、同步歌词与数码表冠控音量。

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
    @Published var lyricPreview = "正在拉取多平台推荐…"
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
        lyricPreview = "正在加载推荐曲目…"
        _ = await bridge.checkHealth()
        let fetched = await bridge.fetchRecommend()
        tracks = fetched
        cursor = fetched.isEmpty ? -1 : 0
        lyricPreview = fetched.isEmpty ? "离线腕表模式" : "已就绪 \(fetched.count) 首曲目"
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
        guard let resolved = await bridge.resolveAudioFull(song: song), let streamUrl = URL(string: resolved.url) else {
            isPlaying = false
            lyricPreview = "未能获取可用流地址"
            return
        }
        let item: AVPlayerItem
        if resolved.headers.isEmpty {
            item = AVPlayerItem(url: streamUrl)
        } else {
            let asset = AVURLAsset(url: streamUrl, options: ["AVURLAssetHTTPHeaderFieldsKey": resolved.headers])
            item = AVPlayerItem(asset: asset)
        }
        player.replaceCurrentItem(with: item)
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
        ZStack {
            LinearGradient(
                colors: [
                    Color(red: 0.043, green: 0.043, blue: 0.051),
                    Color(red: 0.028, green: 0.028, blue: 0.034),
                ],
                startPoint: .top,
                endPoint: .bottom
            )
            .ignoresSafeArea()

            VStack(spacing: 6) {
                Text(ctrl.currentTrack?.title ?? "Coda-Omni")
                    .font(.system(size: 15, weight: .bold))
                    .foregroundColor(.white)
                    .lineLimit(1)

                Text(ctrl.lyricPreview)
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundColor(.white.opacity(0.76))
                    .multilineTextAlignment(.center)
                    .lineLimit(2)

                HStack(spacing: 14) {
                    Button(action: { ctrl.playPrevious() }) {
                        Image(systemName: "backward.fill")
                            .font(.system(size: 15))
                            .foregroundColor(.white)
                    }
                    .buttonStyle(.plain)

                    Button(action: { ctrl.togglePlay() }) {
                        Image(systemName: ctrl.isPlaying ? "pause.fill" : "play.fill")
                            .font(.system(size: 20))
                            .foregroundColor(.white)
                            .offset(x: ctrl.isPlaying ? 0 : 1.5)
                            .frame(width: 46, height: 46)
                            .background(
                                Circle()
                                    .fill(
                                        LinearGradient(
                                            colors: [Color.white.opacity(0.16), Color.white.opacity(0.06)],
                                            startPoint: .top,
                                            endPoint: .bottom
                                        )
                                    )
                            )
                            .overlay(
                                Circle()
                                    .strokeBorder(
                                        LinearGradient(
                                            colors: [Color.white.opacity(0.22), Color.white.opacity(0.07), Color.white.opacity(0.10)],
                                            startPoint: .top,
                                            endPoint: .bottom
                                        ),
                                        lineWidth: 0.75
                                    )
                            )
                    }
                    .buttonStyle(.plain)

                    Button(action: { ctrl.playNext() }) {
                        Image(systemName: "forward.fill")
                            .font(.system(size: 15))
                            .foregroundColor(.white)
                    }
                    .buttonStyle(.plain)
                }
                .padding(.vertical, 4)

                HStack {
                    Image(systemName: "speaker.wave.2.fill")
                        .font(.system(size: 10))
                        .foregroundColor(.white.opacity(0.6))
                    Text("\(Int(crownVolume * 100))%")
                        .font(.system(size: 10.5).monospacedDigit())
                        .foregroundColor(.white.opacity(0.7))
                    Spacer()
                    Button(action: { Task { await ctrl.syncFromBridge() } }) {
                        Image(systemName: "arrow.triangle.2.circlepath")
                            .font(.system(size: 11))
                            .foregroundColor(.white.opacity(0.82))
                    }
                    .buttonStyle(.plain)
                }
                .padding(.horizontal, 6)
            }
            .padding(.horizontal, 8)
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
