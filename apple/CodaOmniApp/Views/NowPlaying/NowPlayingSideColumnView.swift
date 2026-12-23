// Apple 全端正在播放页独立队列与评论子面板视图：支持循环/清空/独立收起（仅关子面板不退出播放大屏）。

import SwiftUI
import UniformTypeIdentifiers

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
    var onClose: (() -> Void)? = nil

    @Namespace private var commentSortNamespace
    @State private var noteDraft = ""
    @State private var draggingQueueKey: String? = nil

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
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("待播队列")
                    .font(.system(size: compact ? 17 : 20, weight: .bold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Text("\(audio.queue.count) 首")
                    .font(.system(size: 11, weight: .semibold).monospacedDigit())
                    .foregroundColor(.white.opacity(0.86))
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2)
                    .background(Color.white.opacity(0.14), in: Capsule())
                Spacer()
                Button(action: { audio.cycleLoopMode() }) {
                    Text(audio.loopMode.displayName)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(.white.opacity(0.90))
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4.5)
                        .background(Color.white.opacity(0.12), in: Capsule())
                }
                .buttonStyle(.plain)
                if !audio.queue.isEmpty {
                    Button(action: { audio.clearQueue() }) {
                        Text("清空")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(.white.opacity(0.74))
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                            .padding(.horizontal, 9)
                            .padding(.vertical, 4.5)
                            .background(Color.white.opacity(0.10), in: Capsule())
                    }
                    .buttonStyle(.plain)
                }
                if let onClose {
                    Button(action: onClose) {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundColor(.white.opacity(0.90))
                            .frame(width: 28, height: 28)
                            .background(Color.white.opacity(0.14), in: Circle())
                    }
                    .buttonStyle(.plain)
                }
            }

            Rectangle().fill(Color.white.opacity(0.12)).frame(height: 0.7)

            ScrollView(showsIndicators: false) {
                LazyVStack(spacing: 7) {
                    ForEach(Array(audio.queue.enumerated()), id: \.offset) { idx, item in
                        let isCurrent = idx == audio.cursor
                        HStack(spacing: 10) {
                            Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                                HStack(spacing: 10) {
                                    ZStack {
                                        ArtworkThumbnailView(urlString: item.coverUrl, cornerRadius: 9)
                                            .frame(width: 44, height: 44)
                                            .clipShape(IosSquircleShape(radius: 9))
                                        if isCurrent {
                                            IosSquircleShape(radius: 9)
                                                .fill(Color.black.opacity(0.45))
                                                .frame(width: 44, height: 44)
                                            if audio.isPlaying {
                                                ThreeBarEqualizerView(color: .white)
                                            }
                                        }
                                    }
                                    VStack(alignment: .leading, spacing: 2) {
                                        HStack(spacing: 6) {
                                            Text(item.title)
                                                .font(.system(size: 14, weight: isCurrent ? .bold : .medium))
                                                .foregroundColor(isCurrent ? accent : .white.opacity(0.94))
                                                .lineLimit(1)
                                            if isCurrent {
                                                Text("播放中")
                                                    .font(.system(size: 9, weight: .semibold))
                                                    .foregroundColor(.white)
                                                    .lineLimit(1)
                                                    .fixedSize(horizontal: true, vertical: false)
                                                    .padding(.horizontal, 6)
                                                    .padding(.vertical, 1.5)
                                                    .background(Color.white.opacity(0.22), in: Capsule())
                                            }
                                        }
                                        Text(item.artistText)
                                            .font(.system(size: 12))
                                            .foregroundColor(.white.opacity(0.64))
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                    if item.durationMs > 0 {
                                        Text(MusicFormatters.formatDuration(ms: item.durationMs))
                                            .font(.system(size: 11).monospacedDigit())
                                            .foregroundColor(.white.opacity(0.48))
                                    }
                                }
                            }
                            .buttonStyle(.plain)

                            Image(systemName: "line.3.horizontal")
                                .font(.system(size: 12, weight: .medium))
                                .foregroundColor(.white.opacity(0.46))
                                .frame(width: 24, height: 24)

                            Button(action: { audio.removeFromQueue(at: idx) }) {
                                Image(systemName: "xmark")
                                    .font(.system(size: 10, weight: .semibold))
                                    .foregroundColor(.white.opacity(0.66))
                                    .frame(width: 24, height: 24)
                                    .background(Color.white.opacity(0.10), in: Circle())
                            }
                            .buttonStyle(.plain)
                        }
                        .padding(8)
                        .background(Color.white.opacity(isCurrent ? 0.18 : 0.06), in: IosSquircleShape(radius: 13))
                        .overlay(IosSquircleShape(radius: 13).strokeBorder(Color.white.opacity(isCurrent ? 0.28 : 0), lineWidth: 0.8))
                        .onDrag {
                            draggingQueueKey = item.songKey
                            return NSItemProvider(object: item.songKey as NSString)
                        }
                        .onDrop(of: [.plainText], delegate: QueueRowDropDelegate(
                            targetKey: item.songKey,
                            draggingKey: $draggingQueueKey,
                            audio: audio
                        ))
                    }
                }
                .padding(.bottom, 16)
            }
        }
    }

    private var commentsListView: some View {
        let countBadge = MusicFormatters.formatCommentCountCompact(total: audio.commentTotalCount)

        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Text("歌曲评论")
                    .font(.system(size: compact ? 17 : 20, weight: .bold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)

                if !countBadge.isEmpty {
                    Text(countBadge)
                        .font(.system(size: 11, weight: .semibold).monospacedDigit())
                        .foregroundColor(.white.opacity(0.88))
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2.5)
                        .background(Color.white.opacity(0.16), in: Capsule())
                }

                Spacer()

                HStack(spacing: 2) {
                    commentSortPill(title: "热门", value: "hot")
                    commentSortPill(title: "最新", value: "latest")
                }
                .padding(3)
                .background(Color.white.opacity(0.10), in: IosSquircleShape(radius: 16))
                .overlay(IosSquircleShape(radius: 16).strokeBorder(Color.white.opacity(0.16), lineWidth: 0.7))
                .animation(.spring(response: 0.30, dampingFraction: 0.78), value: audio.commentSort)

                if let onClose {
                    Button(action: onClose) {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundColor(.white.opacity(0.90))
                            .frame(width: 28, height: 28)
                            .background(Color.white.opacity(0.14), in: Circle())
                    }
                    .buttonStyle(.plain)
                }
            }

            ScrollView(showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if audio.isLoadingComments && audio.comments.isEmpty {
                        HStack(spacing: 8) {
                            ProgressView().tint(.white)
                            Text("正在加载听友评论…").font(.system(size: 13)).foregroundColor(.white.opacity(0.62))
                        }
                        .padding(.top, 28)
                    } else if audio.comments.isEmpty {
                        Text("当前曲目暂无公开听友评论，可在下方写下你的听歌笔记。")
                            .font(.system(size: 13))
                            .foregroundColor(.white.opacity(0.55))
                            .padding(.top, 24)
                    } else {
                        ForEach(audio.comments) { item in
                            HStack(alignment: .top, spacing: 11) {
                                UserAvatarCircleView(
                                    avatarUrl: item.avatarUrl,
                                    fallbackText: item.nickname,
                                    size: 32,
                                    chipBg: Color.white.opacity(0.18),
                                    inkColor: .white
                                )
                                VStack(alignment: .leading, spacing: 5) {
                                    HStack(alignment: .firstTextBaseline) {
                                        Text(item.nickname)
                                            .font(.system(size: 13, weight: .semibold))
                                            .foregroundColor(.white.opacity(0.92))
                                            .lineLimit(1)
                                        if !item.timeLabel.isEmpty {
                                            Text(item.timeLabel)
                                                .font(.system(size: 10.5))
                                                .foregroundColor(.white.opacity(0.46))
                                                .lineLimit(1)
                                        }
                                        Spacer()
                                        HStack(spacing: 4) {
                                            Text("\(item.likedCount)").font(.system(size: 11.5).monospacedDigit())
                                            Image(systemName: "hand.thumbsup.fill").font(.system(size: 11))
                                        }
                                        .foregroundColor(.white.opacity(0.58))
                                    }
                                    Text(item.content)
                                        .font(.system(size: 13.5))
                                        .foregroundColor(.white.opacity(0.90))
                                        .lineSpacing(3)
                                }
                            }
                            .padding(.vertical, 12)
                            Rectangle().fill(Color.white.opacity(0.11)).frame(height: 0.6)
                        }
                    }
                }
            }

            HStack(spacing: 8) {
                TextField("写下此刻的听歌笔记...", text: $noteDraft)
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundColor(.white)
                    .onSubmit { submitLocalNote() }

                Button(action: submitLocalNote) {
                    Image(systemName: "arrow.up")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(noteDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? .white.opacity(0.45) : .black)
                        .frame(width: 28, height: 28)
                        .background(
                            noteDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? Color.white.opacity(0.14) : Color.white,
                            in: Circle()
                        )
                }
                .buttonStyle(.plain)
                .disabled(noteDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            .padding(.leading, 14)
            .padding(.trailing, 6)
            .padding(.vertical, 6)
            .background(Color.white.opacity(0.10), in: IosSquircleShape(radius: 20))
            .overlay(IosSquircleShape(radius: 20).strokeBorder(Color.white.opacity(0.18), lineWidth: 0.7))
        }
    }

    private func commentSortPill(title: String, value: String) -> some View {
        let selected = audio.commentSort == value
        return Button(action: { Task { await audio.switchCommentSort(value) } }) {
            Text(title)
                .font(.system(size: 11.5, weight: selected ? .semibold : .medium))
                .foregroundColor(selected ? .white : .white.opacity(0.62))
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .padding(.horizontal, 12)
                .padding(.vertical, 5)
                .background {
                    if selected {
                        IosSquircleShape(radius: 13)
                            .fill(Color.white.opacity(0.24))
                            .matchedGeometryEffect(id: "commentSortPill", in: commentSortNamespace)
                    }
                }
        }
        .buttonStyle(.plain)
    }

    private func submitLocalNote() {
        let trimmed = noteDraft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        audio.addLocalCommentNote(trimmed)
        noteDraft = ""
    }
}

/// 待播队列跨平台拖拽实时重排代理（iOS / iPadOS / macOS 通用）。
struct QueueRowDropDelegate: DropDelegate {
    let targetKey: String
    @Binding var draggingKey: String?
    let audio: NativeAudioPlayer

    func dropEntered(info: DropInfo) {
        guard let dragged = draggingKey, dragged != targetKey,
              let fromIdx = audio.queue.firstIndex(where: { $0.songKey == dragged }),
              let toIdx = audio.queue.firstIndex(where: { $0.songKey == targetKey }) else { return }
        withAnimation(.spring(response: 0.26, dampingFraction: 0.82)) {
            audio.moveQueueItem(from: fromIdx, to: toIdx)
        }
    }

    func performDrop(info: DropInfo) -> Bool {
        draggingKey = nil
        return true
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        DropProposal(operation: .move)
    }
}
