// watchOS 纯原生 SwiftUI 伴侣端：支持数码表冠调节音量、Bridge 队列同步、微型同步歌词与腕表播控。

import SwiftUI

@main
struct CodaOmniWatchApp: App {
    var body: some Scene {
        WindowGroup {
            WatchPlayerRootView()
        }
    }
}

private struct WatchPlayerRootView: View {
    private let bridge = BridgeClient()
    @State private var tracks: [SongModel] = []
    @State private var cursor = 0
    @State private var isPlaying = false
    @State private var volume = 0.75
    @State private var lyricPreview = "点击同步连接自托管 Bridge"

    private var currentTrack: SongModel? {
        guard !tracks.isEmpty, cursor >= 0, cursor < tracks.count else { return nil }
        return tracks[cursor]
    }

    var body: some View {
        VStack(spacing: 6) {
            Text("Coda-Omni")
                .font(.caption2.weight(.semibold))
                .foregroundColor(Color(red: 0.988, green: 0.235, blue: 0.267))

            Text(currentTrack?.title ?? "未在播放")
                .font(.headline)
                .lineLimit(1)

            Text(lyricPreview)
                .font(.caption2)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
                .lineLimit(2)

            HStack(spacing: 10) {
                Button(action: playPrevious) {
                    Image(systemName: "backward.fill")
                }
                Button(action: togglePlay) {
                    Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                }
                .tint(Color(red: 0.988, green: 0.235, blue: 0.267))
                Button(action: playNext) {
                    Image(systemName: "forward.fill")
                }
            }
            .padding(.top, 2)

            HStack {
                Text("音量 \(Int(volume * 100))%")
                    .font(.caption2.monospacedDigit())
                    .foregroundColor(.secondary)
                Spacer()
                Button("同步") {
                    Task { await syncFromBridge() }
                }
                .font(.caption2)
            }
        }
        .focusable()
        .digitalCrownRotation(
            $volume,
            from: 0.0,
            through: 1.0,
            by: 0.05,
            sensitivity: .medium,
            isContinuous: false,
            isHapticFeedbackEnabled: true
        )
        .padding(.horizontal, 6)
        .onAppear {
            Task { await syncFromBridge() }
        }
    }

    private func togglePlay() {
        isPlaying.toggle()
        lyricPreview = isPlaying
            ? (currentTrack.map { "正在播放 · \($0.artistText)" } ?? "腕表播控已激活")
            : "已暂停"
    }

    private func playPrevious() {
        guard !tracks.isEmpty else { return }
        cursor = cursor > 0 ? cursor - 1 : tracks.count - 1
        isPlaying = true
        lyricPreview = tracks[cursor].artistText
    }

    private func playNext() {
        guard !tracks.isEmpty else { return }
        cursor = (cursor + 1) % tracks.count
        isPlaying = true
        lyricPreview = tracks[cursor].artistText
    }

    private func syncFromBridge() async {
        let ok = await bridge.checkHealth()
        guard ok else {
            lyricPreview = "离线腕表模式"
            return
        }
        let fetched = await bridge.fetchRecommend()
        tracks = fetched
        cursor = 0
        lyricPreview = fetched.isEmpty ? "已连 Bridge · 暂无推荐" : "已同步 \(fetched.count) 首曲目"
    }
}
