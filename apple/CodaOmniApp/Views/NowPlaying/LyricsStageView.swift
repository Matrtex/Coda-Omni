// Apple 全端正在播放页右侧/副面板视图：滚动聚焦逐字景深歌词舞台、待播队列与同心圆角热评/最新评论面板。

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

    @Namespace private var commentSortNamespace
    @State private var noteDraft = ""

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
            HStack {
                Text("待播队列")
                    .font(.system(size: compact ? 17 : 20, weight: .bold))
                    .foregroundColor(.white)
                Text("\(audio.queue.count) 首")
                    .font(.system(size: 12).monospacedDigit())
                    .foregroundColor(.white.opacity(0.56))
                Spacer()
            }

            ScrollView(showsIndicators: false) {
                LazyVStack(spacing: 8) {
                    ForEach(Array(audio.queue.enumerated()), id: \.offset) { idx, item in
                        let isCurrent = idx == audio.cursor
                        HStack(spacing: 10) {
                            Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                                HStack(spacing: 10) {
                                    ZStack {
                                        ArtworkThumbnailView(urlString: item.coverUrl, cornerRadius: 8)
                                            .frame(width: 40, height: 40)
                                            .clipShape(IosSquircleShape(radius: 8))
                                        if isCurrent && audio.isPlaying {
                                            IosSquircleShape(radius: 8)
                                                .fill(Color.black.opacity(0.45))
                                                .frame(width: 40, height: 40)
                                            ThreeBarEqualizerView(color: .white)
                                        }
                                    }
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(item.title)
                                            .font(.system(size: 14, weight: isCurrent ? .bold : .medium))
                                            .foregroundColor(isCurrent ? accent : .white.opacity(0.92))
                                            .lineLimit(1)
                                        Text(item.artistText)
                                            .font(.system(size: 12))
                                            .foregroundColor(.white.opacity(0.62))
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                }
                            }
                            .buttonStyle(.plain)

                            Button(action: { audio.removeFromQueue(at: idx) }) {
                                Image(systemName: "xmark")
                                    .font(.system(size: 10, weight: .semibold))
                                    .foregroundColor(.white.opacity(0.58))
                                    .frame(width: 24, height: 24)
                                    .background(Color.white.opacity(0.10), in: Circle())
                            }
                            .buttonStyle(.plain)
                        }
                        .padding(10)
                        .background(
                            Color.white.opacity(isCurrent ? 0.16 : 0.06),
                            in: IosSquircleShape(radius: 12)
                        )
                    }
                }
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

                if !countBadge.isEmpty {
                    Text(countBadge)
                        .font(.system(size: 11, weight: .semibold).monospacedDigit())
                        .foregroundColor(.white.opacity(0.88))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2.5)
                        .background(Color.white.opacity(0.16), in: Capsule())
                }

                Spacer()

                // 同心圆角「热门 / 最新」切换分段控件（外 16pt + 3pt 留白 + 内 13pt）
                HStack(spacing: 2) {
                    commentSortPill(title: "热门", value: "hot")
                    commentSortPill(title: "最新", value: "latest")
                }
                .padding(3)
                .background(Color.white.opacity(0.10), in: IosSquircleShape(radius: 16))
                .overlay(
                    IosSquircleShape(radius: 16)
                        .strokeBorder(Color.white.opacity(0.16), lineWidth: 0.7)
                )
                .animation(.spring(response: 0.30, dampingFraction: 0.78), value: audio.commentSort)
            }

            ScrollView(showsIndicators: false) {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if audio.isLoadingComments && audio.comments.isEmpty {
                        HStack(spacing: 8) {
                            ProgressView()
                                .tint(.white)
                            Text("正在加载听友评论…")
                                .font(.system(size: 13))
                                .foregroundColor(.white.opacity(0.62))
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
                                            Text("\(item.likedCount)")
                                                .font(.system(size: 11.5).monospacedDigit())
                                            Image(systemName: "hand.thumbsup")
                                                .font(.system(size: 11))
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

                            Rectangle()
                                .fill(Color.white.opacity(0.11))
                                .frame(height: 0.6)
                        }
                    }
                }
            }

            // 底部圆角听歌笔记输入框（IosSquircleShape 20pt）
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
                            noteDraft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                                ? Color.white.opacity(0.14)
                                : Color.white,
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
            .overlay(
                IosSquircleShape(radius: 20)
                    .strokeBorder(Color.white.opacity(0.18), lineWidth: 0.7)
            )
        }
    }

    private func commentSortPill(title: String, value: String) -> some View {
        let selected = audio.commentSort == value
        return Button(action: {
            Task { await audio.switchCommentSort(value) }
        }) {
            Text(title)
                .font(.system(size: 11.5, weight: selected ? .semibold : .medium))
                .foregroundColor(selected ? .white : .white.opacity(0.62))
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

private struct LyricLineMidYPreferenceKey: PreferenceKey {
    static var defaultValue: [Int: CGFloat] = [:]

    static func reduce(value: inout [Int: CGFloat], nextValue: () -> [Int: CGFloat]) {
        value.merge(nextValue(), uniquingKeysWith: { _, new in new })
    }
}

struct LyricsStageView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let compact: Bool
    let cursor: LyricCursorModel

    @State private var isManualBrowsing = false
    @State private var isTouchDragging = false
    @State private var focusedBrowseIndex: Int? = nil
    @State private var lastAutoScrollAt: Date = .distantPast
    @State private var manualResetTask: Task<Void, Never>? = nil

    var body: some View {
        VStack(spacing: 8) {
            GeometryReader { scrollGeo in
                let focusY = scrollGeo.size.height * 0.38
                let visualFocusIndex = isManualBrowsing ? (focusedBrowseIndex ?? cursor.lineIndex) : cursor.lineIndex

                ScrollViewReader { proxy in
                    ScrollView(showsIndicators: false) {
                        LazyVStack(alignment: .leading, spacing: compact ? 14 : 20) {
                            if audio.lyrics.isEmpty {
                                Text("暂无同步歌词")
                                    .font(.system(size: 20, weight: .semibold))
                                    .foregroundColor(.white.opacity(0.55))
                                    .padding(.top, 48)
                            } else {
                                ForEach(Array(audio.lyrics.enumerated()), id: \.element.id) { idx, line in
                                    let isPlaybackActive = idx == cursor.lineIndex
                                    let isFocused = idx == visualFocusIndex
                                    let dist = visualFocusIndex >= 0 ? abs(idx - visualFocusIndex) : idx
                                    let blurRadius: CGFloat = {
                                        if isFocused || DeviceProfile.isLowMemoryDevice { return 0 }
                                        if isManualBrowsing { return min(4.8, CGFloat(dist) * 1.15) }
                                        return min(9.5, CGFloat(dist) * 2.05)
                                    }()
                                    let rowOpacity: Double = {
                                        if isFocused { return 1.0 }
                                        let table = isManualBrowsing
                                            ? [0.64, 0.44, 0.30, 0.20, 0.14]
                                            : [0.46, 0.30, 0.19, 0.11, 0.06]
                                        return table[min(max(dist - 1, 0), table.count - 1)]
                                    }()

                                    VStack(alignment: line.isSecondaryAgent ? .trailing : .leading, spacing: 4) {
                                        wordTimedLineText(
                                            line: line,
                                            isPlaybackActive: isPlaybackActive && !isManualBrowsing,
                                            isFocused: isFocused,
                                            wordIdx: cursor.wordIndex,
                                            wordProgress: cursor.wordProgress
                                        )
                                        if let roman = line.romanization {
                                            Text(roman)
                                                .font(.system(size: compact ? 11 : 12.5))
                                                .foregroundColor(isFocused ? .white.opacity(0.76) : .white.opacity(0.52))
                                        }
                                        if let trans = line.translation {
                                            Text(trans)
                                                .font(.system(size: compact ? 13.5 : 16, weight: .medium))
                                                .foregroundColor(isFocused ? .white.opacity(0.86) : .white.opacity(0.60))
                                        }
                                    }
                                    .id(idx)
                                    .frame(maxWidth: .infinity, alignment: line.isSecondaryAgent ? .trailing : .leading)
                                    .contentShape(Rectangle())
                                    .background(
                                        GeometryReader { rowGeo in
                                            Color.clear.preference(
                                                key: LyricLineMidYPreferenceKey.self,
                                                value: [idx: rowGeo.frame(in: .named("lyricScrollSpace")).midY]
                                            )
                                        }
                                    )
                                    .opacity(rowOpacity)
                                    .blur(radius: blurRadius)
                                    .scaleEffect(
                                        isFocused ? (isManualBrowsing ? 1.02 : 1.03) : max(0.91, 1.0 - CGFloat(dist) * 0.02),
                                        anchor: line.isSecondaryAgent ? .trailing : .leading
                                    )
                                    .animation(.spring(response: 0.40, dampingFraction: 0.84), value: visualFocusIndex)
                                    .onTapGesture {
                                        manualResetTask?.cancel()
                                        manualResetTask = nil
                                        isManualBrowsing = false
                                        focusedBrowseIndex = nil
                                        lastAutoScrollAt = Date()
                                        audio.seek(toMs: line.startMs)
                                    }
                                }
                            }
                        }
                        .padding(.top, compact ? 110 : 210)
                        .padding(.bottom, compact ? 160 : 300)
                    }
                    .coordinateSpace(name: "lyricScrollSpace")
                    .simultaneousGesture(
                        DragGesture(minimumDistance: 6)
                            .onChanged { _ in
                                isTouchDragging = true
                                if !isManualBrowsing {
                                    isManualBrowsing = true
                                }
                                manualResetTask?.cancel()
                            }
                            .onEnded { _ in
                                isTouchDragging = false
                                scheduleReturnToPlayback(proxy: proxy)
                            }
                    )
                    .onPreferenceChange(LyricLineMidYPreferenceKey.self) { frames in
                        guard !frames.isEmpty,
                              let nearest = frames.min(by: { abs($0.value - focusY) < abs($1.value - focusY) })?.key else {
                            return
                        }
                        if isManualBrowsing {
                            if focusedBrowseIndex != nearest {
                                focusedBrowseIndex = nearest
                                if !isTouchDragging {
                                    scheduleReturnToPlayback(proxy: proxy)
                                }
                            }
                        } else if Date().timeIntervalSince(lastAutoScrollAt) > 0.75,
                                  cursor.lineIndex >= 0,
                                  abs(nearest - cursor.lineIndex) >= 2 {
                            isManualBrowsing = true
                            focusedBrowseIndex = nearest
                            if !isTouchDragging {
                                scheduleReturnToPlayback(proxy: proxy)
                            }
                        }
                    }
                    .onChange(of: cursor.lineIndex) { newIdx in
                        guard !isManualBrowsing, newIdx >= 0 else { return }
                        lastAutoScrollAt = Date()
                        withAnimation(.spring(response: 0.48, dampingFraction: 0.86)) {
                            proxy.scrollTo(newIdx, anchor: UnitPoint(x: 0.5, y: 0.38))
                        }
                    }
                }
            }
            .mask(
                LinearGradient(
                    stops: [
                        .init(color: .clear, location: 0),
                        .init(color: .black, location: 0.14),
                        .init(color: .black, location: 0.82),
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
        .onDisappear {
            manualResetTask?.cancel()
            manualResetTask = nil
        }
    }

    private func scheduleReturnToPlayback(proxy: ScrollViewProxy) {
        manualResetTask?.cancel()
        manualResetTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 3_200_000_000)
            guard !Task.isCancelled else { return }
            guard audio.isPlaying else { return }
            isManualBrowsing = false
            focusedBrowseIndex = nil
            lastAutoScrollAt = Date()
            let liveIdx = LyricParser.findCursor(
                lines: audio.lyrics,
                positionMs: audio.positionMs,
                offsetMs: audio.lyricOffsetMs
            ).lineIndex
            if liveIdx >= 0 {
                withAnimation(.spring(response: 0.48, dampingFraction: 0.86)) {
                    proxy.scrollTo(liveIdx, anchor: UnitPoint(x: 0.5, y: 0.38))
                }
            }
        }
    }

    @ViewBuilder
    private func wordTimedLineText(
        line: LyricLineModel,
        isPlaybackActive: Bool,
        isFocused: Bool,
        wordIdx: Int,
        wordProgress: Double
    ) -> some View {
        let size: CGFloat = compact ? (isFocused ? 24 : 18) : (isFocused ? 32 : 23.5)
        if isPlaybackActive {
            karaokeLineText(line: line, size: size, wordIdx: wordIdx, wordProgress: wordProgress)
        } else {
            Text(line.text)
                .font(.system(size: size, weight: isFocused ? .bold : .semibold))
                .foregroundColor(.white)
        }
    }

    private func karaokeLineText(line: LyricLineModel, size: CGFloat, wordIdx: Int, wordProgress: Double) -> Text {
        let chars = Array(line.text)
        guard !chars.isEmpty else {
            return Text("").font(.system(size: size, weight: .bold))
        }
        let cursorPos: Double = {
            if !line.words.isEmpty {
                var acc = 0.0
                for (i, w) in line.words.enumerated() {
                    let wLen = Double(w.text.count)
                    if i < wordIdx {
                        acc += wLen
                    } else if i == wordIdx {
                        acc += wLen * min(1.0, max(0.0, wordProgress))
                        break
                    } else {
                        break
                    }
                }
                return min(Double(chars.count), max(0.0, acc))
            }
            return min(1.0, max(0.0, wordProgress)) * Double(chars.count)
        }()

        let solidCount = min(chars.count, max(0, Int(floor(cursorPos))))
        let frac = cursorPos - Double(solidCount)
        var result = Text("")

        if solidCount > 0 {
            result = result + Text(String(chars[0..<solidCount]))
                .font(.system(size: size, weight: .bold))
                .foregroundColor(.white)
        }
        var nextIdx = solidCount
        if nextIdx < chars.count && cursorPos > 0.01 && cursorPos < Double(chars.count) {
            result = result + Text(String(chars[nextIdx]))
                .font(.system(size: size, weight: .bold))
                .foregroundColor(.white.opacity(frac >= 0.52 ? 0.86 : 0.64))
            nextIdx += 1
            if nextIdx < chars.count && frac >= 0.65 {
                result = result + Text(String(chars[nextIdx]))
                    .font(.system(size: size, weight: .bold))
                    .foregroundColor(.white.opacity(0.62))
                nextIdx += 1
            }
        }
        if nextIdx < chars.count {
            result = result + Text(String(chars[nextIdx..<chars.count]))
                .font(.system(size: size, weight: .bold))
                .foregroundColor(.white.opacity(0.42))
        }
        return result
    }
}
