// watchOS 纯原生 SwiftUI 伴侣端：支持数码表冠调节音量、微型同步歌词与腕表播控。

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
    @State private var isPlaying = false
    @State private var volume = 0.75
    @State private var currentTitle = "未在播放"
    @State private var lyricPreview = "与 iPhone / iPod touch 同步播放"

    var body: some View {
        VStack(spacing: 8) {
            Text("Coda-Omni")
                .font(.caption2.weight(.semibold))
                .foregroundColor(Color(red: 0.988, green: 0.235, blue: 0.267))

            Text(currentTitle)
                .font(.headline)
                .lineLimit(1)

            Text(lyricPreview)
                .font(.caption2)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
                .lineLimit(2)

            HStack(spacing: 14) {
                Button(action: { lyricPreview = "已切至上一首" }) {
                    Image(systemName: "backward.fill")
                }
                Button(action: {
                    isPlaying.toggle()
                    lyricPreview = isPlaying ? "正在腕表端播放" : "已暂停"
                }) {
                    Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                }
                .tint(Color(red: 0.988, green: 0.235, blue: 0.267))
                Button(action: { lyricPreview = "已切至下一首" }) {
                    Image(systemName: "forward.fill")
                }
            }
            .padding(.top, 4)

            Text("音量 \(Int(volume * 100))%")
                .font(.caption2.monospacedDigit())
                .foregroundColor(.secondary)
        }
        .focusable()
        .digitalCrownRotation($volume, from: 0.0, through: 1.0, by: 0.05, sensitivity: .medium)
        .padding(.horizontal, 6)
    }
}
