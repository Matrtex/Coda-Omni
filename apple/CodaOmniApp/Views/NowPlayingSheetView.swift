// Apple 全端正在播放页：自适应 iPod touch 紧凑屏、低内存流光降级与同步歌词。

import SwiftUI

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        GeometryReader { geo in
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let activeIndex = LyricParser.findActiveIndex(lines: audio.lyrics, positionMs: audio.positionMs)

            ZStack {
                LinearGradient(
                    colors: DeviceProfile.isLowMemoryDevice
                        ? [Color(red: 0.14, green: 0.12, blue: 0.24), Color(red: 0.05, green: 0.05, blue: 0.08)]
                        : [Color(red: 0.24, green: 0.14, blue: 0.34), Color(red: 0.11, green: 0.15, blue: 0.28), Color(red: 0.05, green: 0.05, blue: 0.08)],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
                .ignoresSafeArea()

                VStack(spacing: compact ? 12 : 18) {
                    HStack {
                        Button(action: { dismiss() }) {
                            Image(systemName: "chevron.down")
                                .foregroundColor(.white)
                                .padding(10)
                                .background(Color.white.opacity(0.14), in: Circle())
                        }
                        Spacer()
                        Text(audio.qualityLabel)
                            .font(.caption2.weight(.semibold))
                            .foregroundColor(.white.opacity(0.85))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(Color.white.opacity(0.14), in: Capsule())
                        Spacer()
                        Spacer().frame(width: 36)
                    }

                    if let song = audio.currentSong {
                        VStack(spacing: 4) {
                            Text(song.title)
                                .font(compact ? .headline : .title2.bold())
                                .foregroundColor(.white)
                                .lineLimit(1)
                            Text(song.artistText)
                                .font(compact ? .caption : .subheadline)
                                .foregroundColor(.white.opacity(0.7))
                                .lineLimit(1)
                        }
                    }

                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 10) {
                            if audio.lyrics.isEmpty {
                                Text("暂无同步歌词")
                                    .foregroundColor(.white.opacity(0.55))
                                    .padding(.top, 36)
                            } else {
                                ForEach(Array(audio.lyrics.enumerated()), id: \.element.id) { idx, line in
                                    let active = idx == activeIndex
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(line.text)
                                            .font(.system(size: compact ? (active ? 18 : 15) : (active ? 23 : 18), weight: active ? .bold : .medium))
                                            .foregroundColor(active ? .white : .white.opacity(0.38))
                                        if let trans = line.translation {
                                            Text(trans)
                                                .font(.caption)
                                                .foregroundColor(active ? .white.opacity(0.8) : .white.opacity(0.28))
                                        }
                                    }
                                    .onTapGesture { audio.seek(toMs: line.startMs) }
                                }
                            }
                        }
                    }

                    HStack {
                        Text(MusicFormatters.formatDuration(ms: audio.positionMs))
                        Spacer()
                        Text(MusicFormatters.formatDuration(ms: audio.durationMs))
                    }
                    .font(.caption2.monospacedDigit())
                    .foregroundColor(.white.opacity(0.7))

                    HStack(spacing: compact ? 28 : 42) {
                        Button(action: { audio.playPrevious() }) {
                            Image(systemName: "backward.fill").font(.title3).foregroundColor(.white)
                        }
                        Button(action: { audio.togglePlayPause() }) {
                            Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                                .font(.title2)
                                .foregroundColor(.white)
                                .frame(width: compact ? 52 : 62, height: compact ? 52 : 62)
                                .background(Color(red: 0.988, green: 0.235, blue: 0.267), in: Circle())
                        }
                        Button(action: { audio.playNext(manual: true) }) {
                            Image(systemName: "forward.fill").font(.title3).foregroundColor(.white)
                        }
                    }
                }
                .padding(compact ? 14 : 24)
            }
        }
    }
}
