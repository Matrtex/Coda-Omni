// Apple 全端正在播放页：封面四色动态流光、逐字卡拉OK渐亮歌词、评论与队列视图、进度拖动与睡眠定时。

import SwiftUI

private enum SheetSubPanel {
    case lyrics
    case queue
    case comments
}

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss
    @State private var panel: SheetSubPanel = .lyrics
    @State private var isDraggingSlider = false
    @State private var sliderValueMs: Double = 0

    private let sleepPresets = [0, 15, 30, 60]

    var body: some View {
        GeometryReader { geo in
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let cursor = LyricParser.findCursor(
                lines: audio.lyrics,
                positionMs: audio.positionMs,
                offsetMs: audio.lyricOffsetMs
            )
            let palette = audio.fluidPalette

            ZStack {
                LinearGradient(
                    colors: DeviceProfile.isLowMemoryDevice
                        ? [palette.primary.opacity(0.65), palette.deep]
                        : [palette.primary, palette.secondary, palette.deep],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
                .ignoresSafeArea()

                VStack(spacing: compact ? 10 : 14) {
                    HStack {
                        Button(action: { dismiss() }) {
                            Image(systemName: "chevron.down")
                                .foregroundColor(.white)
                                .padding(9)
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

                        HStack(spacing: 6) {
                            panelSwitchBtn(icon: "quote.bubble", target: .lyrics)
                            panelSwitchBtn(icon: "list.bullet", target: .queue)
                            panelSwitchBtn(icon: "text.bubble", target: .comments)
                        }
                    }

                    if let song = audio.currentSong {
                        HStack(spacing: 12) {
                            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 14)
                                .frame(width: compact ? 46 : 60, height: compact ? 46 : 60)
                                .shadow(color: .black.opacity(0.28), radius: 8, y: 4)
                            VStack(alignment: .leading, spacing: 4) {
                                Text(song.title)
                                    .font(compact ? .headline : .title2.bold())
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(compact ? .caption : .subheadline)
                                    .foregroundColor(.white.opacity(0.72))
                                    .lineLimit(1)
                            }
                            Spacer()
                            Button(action: { audio.toggleFavorite(song) }) {
                                Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                                    .font(.title3)
                                    .foregroundColor(audio.isFavorite(song) ? palette.accent : .white.opacity(0.8))
                                    .padding(8)
                            }
                            .buttonStyle(.plain)
                        }
                    }

                    switch panel {
                    case .queue:
                        queueListView(accent: palette.accent)
                    case .comments:
                        commentsListView
                    case .lyrics:
                        lyricStageView(compact: compact, cursor: cursor)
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
                        .accentColor(palette.accent)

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
                                .background(palette.accent, in: Circle())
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

    private func panelSwitchBtn(icon: String, target: SheetSubPanel) -> some View {
        Button(action: { panel = target }) {
            Image(systemName: icon)
                .font(.caption)
                .foregroundColor(.white)
                .padding(8)
                .background(panel == target ? Color.white.opacity(0.28) : Color.white.opacity(0.12), in: Circle())
        }
        .buttonStyle(.plain)
    }

    private func lyricStageView(compact: Bool, cursor: LyricCursorModel) -> some View {
        VStack(spacing: 8) {
            HStack {
                Text(String(format: "歌词偏移 %.1fs", Double(audio.lyricOffsetMs) / 1000.0))
                    .font(.caption2)
                    .foregroundColor(.white.opacity(0.65))
                Spacer()
                Button(action: { audio.adjustLyricOffset(deltaMs: -500) }) {
                    Text("-0.5s").font(.caption2).foregroundColor(.white).padding(.horizontal, 8).padding(.vertical, 4).background(Color.white.opacity(0.14), in: Capsule())
                }.buttonStyle(.plain)
                Button(action: { audio.adjustLyricOffset(deltaMs: 500) }) {
                    Text("+0.5s").font(.caption2).foregroundColor(.white).padding(.horizontal, 8).padding(.vertical, 4).background(Color.white.opacity(0.14), in: Capsule())
                }.buttonStyle(.plain)
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    if audio.lyrics.isEmpty {
                        Text("暂无同步歌词")
                            .foregroundColor(.white.opacity(0.55))
                            .padding(.top, 36)
                    } else {
                        ForEach(Array(audio.lyrics.enumerated()), id: \.element.id) { idx, line in
                            let active = idx == cursor.lineIndex
                            VStack(alignment: line.isSecondaryAgent ? .trailing : .leading, spacing: 2) {
                                wordTimedLineText(line: line, active: active, wordIdx: cursor.wordIndex, compact: compact)
                                if let roman = line.romanization {
                                    Text(roman)
                                        .font(.caption2)
                                        .foregroundColor(active ? .white.opacity(0.7) : .white.opacity(0.24))
                                }
                                if let trans = line.translation {
                                    Text(trans)
                                        .font(.caption)
                                        .foregroundColor(active ? .white.opacity(0.84) : .white.opacity(0.3))
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: line.isSecondaryAgent ? .trailing : .leading)
                            .onTapGesture { audio.seek(toMs: line.startMs) }
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func wordTimedLineText(line: LyricLineModel, active: Bool, wordIdx: Int, compact: Bool) -> some View {
        let size: CGFloat = compact ? (active ? 18 : 15) : (active ? 22 : 17)
        if active && !line.words.isEmpty {
            line.words.enumerated().reduce(Text("")) { acc, pair in
                let passed = pair.offset <= wordIdx
                return acc + Text(pair.element.text)
                    .font(.system(size: size, weight: .bold))
                    .foregroundColor(passed ? .white : .white.opacity(0.45))
            }
        } else {
            Text(line.text)
                .font(.system(size: size, weight: active ? .bold : .medium))
                .foregroundColor(active ? .white : .white.opacity(0.38))
        }
    }

    private func queueListView(accent: Color) -> some View {
        ScrollView {
            LazyVStack(spacing: 8) {
                ForEach(Array(audio.queue.enumerated()), id: \.element.id) { idx, item in
                    Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title)
                                    .font(.subheadline.weight(idx == audio.cursor ? .bold : .regular))
                                    .foregroundColor(idx == audio.cursor ? accent : .white)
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

    private var commentsListView: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
                if audio.comments.isEmpty {
                    Text("当前曲目暂无评论，或所选音源未开启评论能力。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.55))
                        .padding(.top, 24)
                } else {
                    ForEach(audio.comments) { item in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(item.nickname).font(.caption.weight(.semibold)).foregroundColor(.white.opacity(0.85))
                                Spacer()
                                Text("♥ \(item.likedCount)").font(.caption2).foregroundColor(.white.opacity(0.5))
                            }
                            Text(item.content).font(.caption).foregroundColor(.white.opacity(0.9))
                        }
                        .padding(10)
                        .background(Color.white.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
                    }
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
