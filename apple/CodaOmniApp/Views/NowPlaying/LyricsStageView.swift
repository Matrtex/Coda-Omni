// Apple 全端 Apple Music 风格大字滚动歌词舞台：逐字高亮、上下羽化遮罩、悬浮翻译开关与折叠偏移调节。

import SwiftUI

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
    @State private var showTranslation = true
    @State private var showOffsetTools = false
    @State private var alignOverride: Bool? = nil

    private var hasAnyTranslation: Bool {
        audio.lyrics.contains { !($0.translation ?? "").isEmpty }
    }

    /// 中文短句自动居中大字展示（消除右侧大面积留白），多词长行保持左对齐。
    private var centerAligned: Bool {
        if let alignOverride { return alignOverride }
        guard !audio.lyrics.isEmpty else { return true }
        if audio.lyrics.contains(where: { $0.isSecondaryAgent }) { return false }
        var sum = 0.0
        var count = 0
        for line in audio.lyrics {
            let trimmed = line.text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { continue }
            var vlen = 0.0
            for scalar in trimmed.unicodeScalars {
                vlen += scalar.value > 0x2E80 ? 1.45 : 1.0
            }
            sum += vlen
            count += 1
        }
        return count > 0 && (sum / Double(count)) <= 17.5
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            GeometryReader { scrollGeo in
                let focusY = scrollGeo.size.height * 0.34
                let visualFocusIndex = isManualBrowsing ? (focusedBrowseIndex ?? cursor.lineIndex) : cursor.lineIndex

                ScrollViewReader { proxy in
                    ScrollView(showsIndicators: false) {
                        LazyVStack(alignment: .leading, spacing: compact ? 16 : 22) {
                            if audio.lyrics.isEmpty {
                                Text("暂无同步歌词")
                                    .font(.system(size: 22, weight: .bold))
                                    .foregroundColor(.white.opacity(0.60))
                                    .padding(.top, 48)
                            } else {
                                ForEach(Array(audio.lyrics.enumerated()), id: \.element.id) { idx, line in
                                    let isPlaybackActive = idx == cursor.lineIndex
                                    let isFocused = idx == visualFocusIndex
                                    let dist = visualFocusIndex >= 0 ? abs(idx - visualFocusIndex) : idx
                                    let blurRadius: CGFloat = {
                                        if isFocused || DeviceProfile.isLowMemoryDevice { return 0 }
                                        if isManualBrowsing { return min(3.8, CGFloat(dist) * 1.0) }
                                        return min(5.5, CGFloat(dist) * 1.45)
                                    }()
                                    let rowOpacity: Double = {
                                        if isFocused { return 1.0 }
                                        let table = isManualBrowsing
                                            ? [0.64, 0.44, 0.30, 0.20, 0.14]
                                            : [0.48, 0.30, 0.18, 0.12, 0.08]
                                        return table[min(max(dist - 1, 0), table.count - 1)]
                                    }()

                                    let hAlign: HorizontalAlignment = line.isSecondaryAgent ? .trailing : (centerAligned ? .center : .leading)
                                    let frameAlign: Alignment = line.isSecondaryAgent ? .trailing : (centerAligned ? .center : .leading)
                                    let txtAlign: TextAlignment = line.isSecondaryAgent ? .trailing : (centerAligned ? .center : .leading)

                                    VStack(alignment: hAlign, spacing: 4) {
                                        wordTimedLineText(
                                            line: line,
                                            isPlaybackActive: isPlaybackActive && !isManualBrowsing,
                                            isFocused: isFocused,
                                            centered: centerAligned,
                                            wordIdx: cursor.wordIndex,
                                            wordProgress: cursor.wordProgress
                                        )
                                        .multilineTextAlignment(txtAlign)
                                        if let roman = line.romanization {
                                            Text(roman)
                                                .font(.system(size: compact ? 11 : 12.5))
                                                .foregroundColor(isFocused ? .white.opacity(0.76) : .white.opacity(0.52))
                                                .multilineTextAlignment(txtAlign)
                                        }
                                        if showTranslation, let trans = line.translation {
                                            Text(trans)
                                                .font(.system(size: compact ? 14 : 16, weight: .medium))
                                                .foregroundColor(isFocused ? .white.opacity(0.84) : .white.opacity(0.62))
                                                .multilineTextAlignment(txtAlign)
                                        }
                                    }
                                    .id(idx)
                                    .frame(maxWidth: .infinity, alignment: frameAlign)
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
                                        isFocused ? 1.02 : max(0.92, 1.0 - CGFloat(dist) * 0.018),
                                        anchor: line.isSecondaryAgent ? .trailing : (centerAligned ? .center : .leading)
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
                        .padding(.top, compact ? 56 : 96)
                        .padding(.bottom, compact ? 130 : 220)
                    }
                    .coordinateSpace(name: "lyricScrollSpace")
                    .simultaneousGesture(
                        DragGesture(minimumDistance: 6)
                            .onChanged { _ in
                                isTouchDragging = true
                                if !isManualBrowsing { isManualBrowsing = true }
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
                                if !isTouchDragging { scheduleReturnToPlayback(proxy: proxy) }
                            }
                        } else if Date().timeIntervalSince(lastAutoScrollAt) > 0.75,
                                  cursor.lineIndex >= 0,
                                  abs(nearest - cursor.lineIndex) >= 2 {
                            isManualBrowsing = true
                            focusedBrowseIndex = nearest
                            if !isTouchDragging { scheduleReturnToPlayback(proxy: proxy) }
                        }
                    }
                    .onChange(of: cursor.lineIndex) { newIdx in
                        guard !isManualBrowsing, newIdx >= 0 else { return }
                        lastAutoScrollAt = Date()
                        withAnimation(.spring(response: 0.48, dampingFraction: 0.86)) {
                            proxy.scrollTo(newIdx, anchor: UnitPoint(x: 0.5, y: 0.34))
                        }
                    }
                }
            }
            .mask(
                LinearGradient(
                    stops: [
                        .init(color: .clear, location: 0),
                        .init(color: .black, location: 0.10),
                        .init(color: .black, location: 0.84),
                        .init(color: .clear, location: 1),
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
            )

            // Apple Music 风格视口底部悬浮角标：左翻译开关 + 右折叠偏移调节
            HStack(spacing: 8) {
                if hasAnyTranslation {
                    Button(action: { withAnimation(.easeInOut(duration: 0.18)) { showTranslation.toggle() } }) {
                        Image(systemName: "character.bubble")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(showTranslation ? Color(red: 0.08, green: 0.085, blue: 0.11) : .white)
                            .frame(width: 34, height: 34)
                            .background(showTranslation ? Color.white.opacity(0.88) : Color.white.opacity(0.16), in: Circle())
                    }
                    .buttonStyle(.plain)
                }

                Spacer()

                if showOffsetTools {
                    HStack(spacing: 6) {
                        Button(action: { audio.adjustLyricOffset(deltaMs: -500) }) {
                            Text("-0.5s").font(.system(size: 11, weight: .semibold)).foregroundColor(.white)
                                .padding(.horizontal, 6).padding(.vertical, 3)
                        }
                        .buttonStyle(.plain)
                        Text(String(format: "%.1fs", Double(audio.lyricOffsetMs) / 1000.0))
                            .font(.system(size: 10.5).monospacedDigit())
                            .foregroundColor(.white.opacity(0.78))
                        Button(action: { audio.adjustLyricOffset(deltaMs: 500) }) {
                            Text("+0.5s").font(.system(size: 11, weight: .semibold)).foregroundColor(.white)
                                .padding(.horizontal, 6).padding(.vertical, 3)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(Color.white.opacity(0.16), in: Capsule())
                    .transition(.opacity)
                }

                Button(action: { withAnimation(.easeInOut(duration: 0.18)) { alignOverride = !centerAligned } }) {
                    Image(systemName: centerAligned ? "text.aligncenter" : "text.alignleft")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(.white)
                        .frame(width: 34, height: 34)
                        .background(Color.white.opacity(0.14), in: Circle())
                }
                .buttonStyle(.plain)

                Button(action: { withAnimation(.easeInOut(duration: 0.18)) { showOffsetTools.toggle() } }) {
                    Image(systemName: "slider.horizontal.3")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(.white)
                        .frame(width: 34, height: 34)
                        .background(
                            (showOffsetTools || audio.lyricOffsetMs != 0) ? Color.white.opacity(0.28) : Color.white.opacity(0.14),
                            in: Circle()
                        )
                }
                .buttonStyle(.plain)
            }
            .padding(.bottom, 6)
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
            guard !Task.isCancelled, audio.isPlaying else { return }
            isManualBrowsing = false
            focusedBrowseIndex = nil
            lastAutoScrollAt = Date()
            let liveIdx = LyricParser.findCursor(lines: audio.lyrics, positionMs: audio.positionMs, offsetMs: audio.lyricOffsetMs).lineIndex
            if liveIdx >= 0 {
                withAnimation(.spring(response: 0.48, dampingFraction: 0.86)) {
                    proxy.scrollTo(liveIdx, anchor: UnitPoint(x: 0.5, y: 0.34))
                }
            }
        }
    }

    @ViewBuilder
    private func wordTimedLineText(
        line: LyricLineModel,
        isPlaybackActive: Bool,
        isFocused: Bool,
        centered: Bool,
        wordIdx: Int,
        wordProgress: Double
    ) -> some View {
        let size: CGFloat = compact
            ? (isFocused ? (centered ? 28 : 25) : (centered ? 23 : 21))
            : (isFocused ? (centered ? 32 : 29) : (centered ? 25.5 : 23.5))
        if isPlaybackActive {
            karaokeLineText(line: line, size: size, wordIdx: wordIdx, wordProgress: wordProgress)
        } else {
            Text(line.text)
                .font(.system(size: size, weight: .bold))
                .foregroundColor(.white)
        }
    }

    private func karaokeLineText(line: LyricLineModel, size: CGFloat, wordIdx: Int, wordProgress: Double) -> Text {
        let chars = Array(line.text)
        guard !chars.isEmpty else { return Text("").font(.system(size: size, weight: .bold)) }
        let cursorPos: Double = {
            if !line.words.isEmpty {
                var acc = 0.0
                for (i, w) in line.words.enumerated() {
                    let wLen = Double(w.text.count)
                    if i < wordIdx { acc += wLen }
                    else if i == wordIdx { acc += wLen * min(1.0, max(0.0, wordProgress)); break }
                    else { break }
                }
                return min(Double(chars.count), max(0.0, acc))
            }
            return min(1.0, max(0.0, wordProgress)) * Double(chars.count)
        }()

        let solidCount = min(chars.count, max(0, Int(floor(cursorPos))))
        let frac = cursorPos - Double(solidCount)
        var result = Text("")

        if solidCount > 0 {
            result = result + Text(String(chars[0..<solidCount])).font(.system(size: size, weight: .bold)).foregroundColor(.white)
        }
        var nextIdx = solidCount
        if nextIdx < chars.count && cursorPos > 0.01 && cursorPos < Double(chars.count) {
            result = result + Text(String(chars[nextIdx])).font(.system(size: size, weight: .bold))
                .foregroundColor(.white.opacity(frac >= 0.52 ? 0.88 : 0.64))
            nextIdx += 1
            if nextIdx < chars.count && frac >= 0.65 {
                result = result + Text(String(chars[nextIdx])).font(.system(size: size, weight: .bold)).foregroundColor(.white.opacity(0.60))
                nextIdx += 1
            }
        }
        if nextIdx < chars.count {
            result = result + Text(String(chars[nextIdx..<chars.count])).font(.system(size: size, weight: .bold)).foregroundColor(.white.opacity(0.42))
        }
        return result
    }
}
