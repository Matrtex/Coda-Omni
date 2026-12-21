// Apple 全端正在播放页右侧/副面板视图：逐字景深歌词舞台、待播队列与听友评论列表。

import SwiftUI

enum NowPlayingSubPanel {
    case artwork
    case lyrics
    case queue
    case comments
}

struct NowPlayingSideColumnView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let panel: NowPlayingSubPanel
    let compact: Bool
    let cursor: LyricCursorModel
    let accent: Color

    var body: some View {
        switch panel {
        case .queue:
            queueListView
        case .comments:
            commentsListView
        case .lyrics, .artwork:
            LyricsStageView(compact: compact, cursor: cursor)
        }
    }

    private var queueListView: some View {
        ScrollView(showsIndicators: false) {
            LazyVStack(spacing: 8) {
                ForEach(Array(audio.queue.enumerated()), id: \.element.id) { idx, item in
                    Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                        HStack(spacing: 10) {
                            ArtworkThumbnailView(urlString: item.coverUrl, cornerRadius: 8)
                                .frame(width: 40, height: 40)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.title)
                                    .font(.system(size: 14, weight: idx == audio.cursor ? .bold : .medium))
                                    .foregroundColor(idx == audio.cursor ? accent : .white)
                                    .lineLimit(1)
                                Text(item.artistText)
                                    .font(.system(size: 12))
                                    .foregroundColor(.white.opacity(0.62))
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                        .padding(10)
                        .background(
                            Color.white.opacity(idx == audio.cursor ? 0.16 : 0.06),
                            in: RoundedRectangle(cornerRadius: 12, style: .continuous)
                        )
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var commentsListView: some View {
        ScrollView(showsIndicators: false) {
            LazyVStack(alignment: .leading, spacing: 10) {
                if audio.comments.isEmpty {
                    Text("当前曲目暂无评论，或所选音源未开启评论能力。")
                        .font(.system(size: 13))
                        .foregroundColor(.white.opacity(0.55))
                        .padding(.top, 24)
                } else {
                    ForEach(audio.comments) { item in
                        VStack(alignment: .leading, spacing: 5) {
                            HStack {
                                Text(item.nickname).font(.system(size: 12, weight: .semibold)).foregroundColor(.white.opacity(0.85))
                                Spacer()
                                Text("♥ \(item.likedCount)").font(.system(size: 11)).foregroundColor(.white.opacity(0.5))
                            }
                            Text(item.content).font(.system(size: 13.5)).foregroundColor(.white.opacity(0.92))
                        }
                        .padding(12)
                        .background(Color.white.opacity(0.08), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                }
            }
        }
    }
}

struct LyricsStageView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let compact: Bool
    let cursor: LyricCursorModel

    var body: some View {
        VStack(spacing: 8) {
            ScrollView(showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: compact ? 14 : 20) {
                    if audio.lyrics.isEmpty {
                        Text("暂无同步歌词")
                            .font(.system(size: 20, weight: .semibold))
                            .foregroundColor(.white.opacity(0.55))
                            .padding(.top, 48)
                    } else {
                        ForEach(Array(audio.lyrics.enumerated()), id: \.element.id) { idx, line in
                            let active = idx == cursor.lineIndex
                            let dist = cursor.lineIndex >= 0 ? abs(idx - cursor.lineIndex) : 0
                            let blurRadius: CGFloat = (active || DeviceProfile.isLowMemoryDevice) ? 0 : min(3.0, CGFloat(dist) * 0.9)

                            VStack(alignment: line.isSecondaryAgent ? .trailing : .leading, spacing: 4) {
                                wordTimedLineText(line: line, active: active, wordIdx: cursor.wordIndex)
                                if let roman = line.romanization {
                                    Text(roman)
                                        .font(.system(size: compact ? 11 : 12.5))
                                        .foregroundColor(active ? .white.opacity(0.72) : .white.opacity(0.24))
                                }
                                if let trans = line.translation {
                                    Text(trans)
                                        .font(.system(size: compact ? 13.5 : 16, weight: .medium))
                                        .foregroundColor(active ? .white.opacity(0.84) : .white.opacity(0.3))
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: line.isSecondaryAgent ? .trailing : .leading)
                            .blur(radius: blurRadius)
                            .scaleEffect(active ? 1.02 : 1.0, anchor: line.isSecondaryAgent ? .trailing : .leading)
                            .animation(.easeOut(duration: 0.3), value: cursor.lineIndex)
                            .onTapGesture { audio.seek(toMs: line.startMs) }
                        }
                    }
                }
                .padding(.vertical, compact ? 28 : 48)
            }
            .mask(
                LinearGradient(
                    stops: [
                        .init(color: .clear, location: 0),
                        .init(color: .black, location: 0.12),
                        .init(color: .black, location: 0.84),
                        .init(color: .clear, location: 1),
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
            )

            HStack(spacing: 8) {
                Text(String(format: "偏移 %.1fs", Double(audio.lyricOffsetMs) / 1000.0))
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundColor(.white.opacity(0.55))
                Spacer()
                Button(action: { audio.adjustLyricOffset(deltaMs: -500) }) {
                    Text("-0.5s")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(.white.opacity(0.86))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.12), in: Capsule())
                }
                .buttonStyle(.plain)
                Button(action: { audio.adjustLyricOffset(deltaMs: 500) }) {
                    Text("+0.5s")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(.white.opacity(0.86))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.12), in: Capsule())
                }
                .buttonStyle(.plain)
            }
        }
    }

    @ViewBuilder
    private func wordTimedLineText(line: LyricLineModel, active: Bool, wordIdx: Int) -> some View {
        let size: CGFloat = compact ? (active ? 22 : 18) : (active ? 29 : 24)
        if active && !line.words.isEmpty {
            line.words.enumerated().reduce(Text("")) { acc, pair in
                let passed = pair.offset <= wordIdx
                return acc + Text(pair.element.text)
                    .font(.system(size: size, weight: .bold))
                    .foregroundColor(passed ? .white : .white.opacity(0.42))
            }
        } else {
            Text(line.text)
                .font(.system(size: size, weight: .bold))
                .foregroundColor(active ? .white : .white.opacity(0.32))
        }
    }
}
