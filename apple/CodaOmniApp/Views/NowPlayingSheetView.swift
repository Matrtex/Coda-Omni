// Apple 全端正在播放页：自适应 iPod touch 紧凑屏、低内存流光降级、进度拖动、歌词偏移微调、睡眠定时与队列抽屉。

import SwiftUI

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss
    @State private var showQueue = false
    @State private var isDraggingSlider = false
    @State private var sliderValueMs: Double = 0

    private let sleepPresets = [0, 15, 30, 60]
    private let accentColor = Color(red: 0.988, green: 0.235, blue: 0.267)

    var body: some View {
        GeometryReader { geo in
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let activeIndex = LyricParser.findActiveIndex(
                lines: audio.lyrics,
                positionMs: audio.positionMs,
                offsetMs: audio.lyricOffsetMs
            )

            ZStack {
                LinearGradient(
                    colors: DeviceProfile.isLowMemoryDevice
                        ? [Color(red: 0.14, green: 0.12, blue: 0.24), Color(red: 0.05, green: 0.05, blue: 0.08)]
                        : [Color(red: 0.24, green: 0.14, blue: 0.34), Color(red: 0.11, green: 0.15, blue: 0.28), Color(red: 0.05, green: 0.05, blue: 0.08)],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
                .ignoresSafeArea()

                VStack(spacing: compact ? 10 : 16) {
                    HStack {
                        Button(action: { dismiss() }) {
                            Image(systemName: "chevron.down")
                                .foregroundColor(.white)
                                .padding(10)
                                .background(Color.white.opacity(0.14), in: Circle())
                        }
                        .buttonStyle(.plain)

                        Spacer()
                        Text(audio.qualityLabel)
                            .font(.caption2.weight(.semibold))
                            .foregroundColor(.white.opacity(0.88))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(Color.white.opacity(0.14), in: Capsule())
                        Spacer()

                        Button(action: { showQueue.toggle() }) {
                            Image(systemName: showQueue ? "quote.bubble" : "list.bullet")
                                .foregroundColor(.white)
                                .padding(10)
                                .background(Color.white.opacity(0.14), in: Circle())
                        }
                        .buttonStyle(.plain)
                    }

                    if let song = audio.currentSong {
                        HStack {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(song.title)
                                    .font(compact ? .headline : .title2.bold())
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(compact ? .caption : .subheadline)
                                    .foregroundColor(.white.opacity(0.7))
                                    .lineLimit(1)
                            }
                            Spacer()
                            Button(action: { audio.toggleFavorite(song) }) {
                                Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                                    .font(.title3)
                                    .foregroundColor(audio.isFavorite(song) ? accentColor : .white.opacity(0.8))
                                    .padding(8)
                            }
                            .buttonStyle(.plain)
                        }
                    }

                    if showQueue {
                        queueListView
                    } else {
                        lyricStageView(compact: compact, activeIndex: activeIndex)
                    }

                    VStack(spacing: 4) {
                        Slider(
                            value: Binding(
                                get: { isDraggingSlider ? sliderValueMs : Double(audio.positionMs) },
                                set: { sliderValueMs = $0 }
                            ),
                            in: 0...Double(max(audio.durationMs, 1000)),
                            onEditingChanged: { editing in
                                isDraggingSlider = editing
                                if !editing {
                                    audio.seek(toMs: Int(sliderValueMs))
                                }
                            }
                        )
                        .accentColor(accentColor)

                        HStack {
                            Text(MusicFormatters.formatDuration(ms: isDraggingSlider ? Int(sliderValueMs) : audio.positionMs))
                            Spacer()
                            Text(MusicFormatters.formatDuration(ms: audio.durationMs))
                        }
                        .font(.caption2.monospacedDigit())
                        .foregroundColor(.white.opacity(0.7))
                    }

                    HStack(spacing: compact ? 18 : 30) {
                        Button(action: { audio.cycleLoopMode() }) {
                            Image(systemName: audio.loopMode.symbolName)
                                .font(.callout)
                                .foregroundColor(.white.opacity(0.85))
                        }
                        .buttonStyle(.plain)

                        Button(action: { audio.playPrevious() }) {
                            Image(systemName: "backward.fill").font(.title3).foregroundColor(.white)
                        }
                        .buttonStyle(.plain)

                        Button(action: { audio.togglePlayPause() }) {
                            Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                                .font(.title2)
                                .foregroundColor(.white)
                                .frame(width: compact ? 52 : 62, height: compact ? 52 : 62)
                                .background(accentColor, in: Circle())
                        }
                        .buttonStyle(.plain)

                        Button(action: { audio.playNext(manual: true) }) {
                            Image(systemName: "forward.fill").font(.title3).foregroundColor(.white)
                        }
                        .buttonStyle(.plain)

                        Button(action: cycleSleepTimer) {
                            Text(audio.sleepMinutesLeft > 0 ? "\(audio.sleepMinutesLeft)m" : "定时")
                                .font(.caption2.weight(.semibold))
                                .foregroundColor(.white.opacity(0.85))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(Color.white.opacity(0.14), in: Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(compact ? 14 : 24)
            }
        }
        #if os(macOS)
        .frame(minWidth: 460, minHeight: 580)
        #endif
    }

    private func lyricStageView(compact: Bool, activeIndex: Int) -> some View {
        VStack(spacing: 8) {
            HStack {
                Text(String(format: "歌词偏移 %.1fs", Double(audio.lyricOffsetMs) / 1000.0))
                    .font(.caption2)
                    .foregroundColor(.white.opacity(0.65))
                Spacer()
                Button(action: { audio.adjustLyricOffset(deltaMs: -500) }) {
                    Text("-0.5s")
                        .font(.caption2)
                        .foregroundColor(.white)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.14), in: Capsule())
                }
                .buttonStyle(.plain)
                Button(action: { audio.adjustLyricOffset(deltaMs: 500) }) {
                    Text("+0.5s")
                        .font(.caption2)
                        .foregroundColor(.white)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.14), in: Capsule())
                }
                .buttonStyle(.plain)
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
                                    .font(.system(size: compact ? (active ? 18 : 15) : (active ? 22 : 17), weight: active ? .bold : .medium))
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
        }
    }

    private var queueListView: some View {
        ScrollView {
            LazyVStack(spacing: 8) {
                ForEach(Array(audio.queue.enumerated()), id: \.element.id) { idx, item in
                    Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title)
                                    .font(.subheadline.weight(idx == audio.cursor ? .bold : .regular))
                                    .foregroundColor(idx == audio.cursor ? accentColor : .white)
                                    .lineLimit(1)
                                Text(item.artistText)
                                    .font(.caption2)
                                    .foregroundColor(.white.opacity(0.62))
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                        .padding(10)
                        .background(Color.white.opacity(idx == audio.cursor ? 0.14 : 0.06), in: RoundedRectangle(cornerRadius: 10))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private func cycleSleepTimer() {
        let idx = sleepPresets.firstIndex(of: audio.sleepMinutesLeft) ?? 0
        let next = sleepPresets[(idx + 1) % sleepPresets.count]
        audio.setSleepTimer(minutes: next)
    }
}
