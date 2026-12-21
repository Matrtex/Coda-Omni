// Apple 全端影院级正在播放主视图：下拉缩放手势收起、弹性音质切换浮层、评论总数角标与细轨水珠进度条。

import SwiftUI

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss
    var onDismiss: (() -> Void)? = nil

    @State private var panel: NowPlayingSubPanel = .lyrics
    @State private var scrubbingMs: Int?
    @State private var showQualityPicker = false
    @State private var dragOffsetY: CGFloat = 0

    private let sleepPresets = [0, 15, 30, 60]

    private func closeStage() {
        showQualityPicker = false
        if let onDismiss {
            onDismiss()
        } else {
            dismiss()
        }
    }

    var body: some View {
        let clampedDrag = max(0, dragOffsetY)
        let dragScale = 1.0 - min(clampedDrag / 1600.0, 0.08)
        let dragCornerRadius = min(clampedDrag / 5.0, 36.0)

        GeometryReader { geo in
            let isWide = geo.size.width >= 700
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let cursor = LyricParser.findCursor(
                lines: audio.lyrics,
                positionMs: audio.positionMs,
                offsetMs: audio.lyricOffsetMs
            )
            let palette = audio.fluidPalette

            ZStack {
                FluidAmbientBackground(
                    palette: palette,
                    isLowMemory: DeviceProfile.isLowMemoryDevice,
                    hasArtwork: audio.currentSong?.coverUrl != nil
                )
                .onTapGesture {
                    if showQualityPicker {
                        withAnimation(.spring(response: 0.26, dampingFraction: 0.80)) {
                            showQualityPicker = false
                        }
                    }
                }

                VStack(spacing: compact ? 8 : 14) {
                    // 极简顶部抓手条（零悬停背景框，支持轻点或按住随手势下拉缩放收起）
                    Button(action: closeStage) {
                        Capsule()
                            .fill(Color.white.opacity(0.38))
                            .frame(width: 40, height: 5)
                            .padding(.horizontal, 48)
                            .padding(.vertical, 8)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .simultaneousGesture(grabberDismissGesture)

                    if isWide {
                        HStack(spacing: 42) {
                            playerDeckColumn(compact: false, artworkSize: min(geo.size.width * 0.36, 360))
                                .frame(maxWidth: 400)

                            NowPlayingSideColumnView(panel: panel, compact: false, cursor: cursor, accent: .white)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                        .padding(.horizontal, 28)
                        .padding(.bottom, 14)
                    } else if panel == .artwork {
                        playerDeckColumn(
                            compact: compact,
                            artworkSize: min(geo.size.width - (compact ? 42 : 56), compact ? 220 : 340)
                        )
                        .padding(.horizontal, compact ? 16 : 26)
                        .padding(.bottom, compact ? 10 : 18)
                    } else {
                        VStack(spacing: compact ? 10 : 14) {
                            if let song = audio.currentSong {
                                compactTrackHeader(song: song, compact: compact)
                            }

                            NowPlayingSideColumnView(panel: panel, compact: compact, cursor: cursor, accent: .white)

                            compactFooterControls(compact: compact)
                        }
                        .padding(.horizontal, compact ? 16 : 24)
                        .padding(.bottom, compact ? 10 : 18)
                    }
                }
                .padding(.top, compact ? 6 : 10)
            }
            .clipShape(IosSquircleShape(radius: dragCornerRadius))
            .scaleEffect(dragScale)
            .offset(y: clampedDrag)
            .shadow(color: Color.black.opacity(clampedDrag > 2 ? 0.38 : 0.0), radius: 28, y: 12)
        }
        #if os(macOS)
        .frame(minWidth: 780, minHeight: 560)
        #endif
        .onAppear {
            // 每次打开播放大屏重置评论/队列状态：演示截屏优先歌词页，常规打开回归默认封面/歌词主舞台
            panel = ShowcaseLaunchOptions.openNowPlayingOnLaunch ? .lyrics : .artwork
        }
    }

    private var grabberDismissGesture: some Gesture {
        DragGesture(minimumDistance: 6)
            .onChanged { value in
                if value.translation.height > 0 {
                    dragOffsetY = value.translation.height
                }
            }
            .onEnded { value in
                finishDismissDrag(predictedHeight: value.predictedEndTranslation.height)
            }
    }

    private var artworkDismissGesture: some Gesture {
        DragGesture(minimumDistance: 16)
            .onChanged { value in
                let dy = value.translation.height
                let dx = abs(value.translation.width)
                if dy > 0 && dy > dx * 1.2 {
                    dragOffsetY = dy
                }
            }
            .onEnded { value in
                finishDismissDrag(predictedHeight: value.predictedEndTranslation.height)
            }
    }

    private func finishDismissDrag(predictedHeight: CGFloat) {
        if dragOffsetY > 120 || predictedHeight > 260 {
            withAnimation(.easeOut(duration: 0.20)) {
                dragOffsetY = 0
                closeStage()
            }
        } else {
            withAnimation(.spring(response: 0.36, dampingFraction: 0.80)) {
                dragOffsetY = 0
            }
        }
    }

    private func playerDeckColumn(compact: Bool, artworkSize: CGFloat) -> some View {
        let displayedPos = scrubbingMs ?? audio.positionMs
        let duration = max(audio.durationMs, 1000)
        let progress = Double(displayedPos) / Double(duration)
        let remain = max(0, audio.durationMs - displayedPos)

        return VStack(spacing: compact ? 14 : 20) {
            Spacer(minLength: 0)

            if let song = audio.currentSong {
                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: compact ? 16 : 20)
                    .frame(width: artworkSize, height: artworkSize)
                    .clipShape(IosSquircleShape(radius: compact ? 16 : 20))
                    .overlay(
                        IosSquircleShape(radius: compact ? 16 : 20)
                            .stroke(Color.white.opacity(0.14), lineWidth: 0.8)
                    )
                    .shadow(color: Color.black.opacity(0.45), radius: 28, y: 16)
                    .scaleEffect(audio.isPlaying ? 1.0 : 0.88)
                    .animation(.spring(response: 0.42, dampingFraction: 0.78), value: audio.isPlaying)
                    .gesture(artworkDismissGesture)

                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(song.title)
                            .font(.system(size: compact ? 18 : 22, weight: .bold))
                            .foregroundColor(.white)
                            .lineLimit(1)
                        Text(song.artistText)
                            .font(.system(size: compact ? 13.5 : 15))
                            .foregroundColor(.white.opacity(0.7))
                            .lineLimit(1)
                    }
                    Spacer()
                    Button(action: { audio.toggleFavorite(song) }) {
                        Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                            .font(.system(size: 20, weight: .semibold))
                            .foregroundColor(audio.isFavorite(song) ? Color(red: 0.98, green: 0.18, blue: 0.28) : .white.opacity(0.86))
                            .padding(6)
                    }
                    .buttonStyle(.plain)
                }
            }

            VStack(spacing: 4) {
                FluidScrubberBar(
                    progress: progress,
                    onScrubChanged: { frac in
                        scrubbingMs = Int(frac * Double(duration))
                    },
                    onScrubEnded: { frac in
                        let target = Int(frac * Double(duration))
                        scrubbingMs = nil
                        audio.seek(toMs: target)
                    }
                )

                HStack {
                    Text(MusicFormatters.formatDuration(ms: displayedPos))
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.62))
                    Spacer()
                    qualityPillButton
                    Spacer()
                    Text("-\(MusicFormatters.formatDuration(ms: remain))")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.62))
                }
            }
            .zIndex(30)

            HStack {
                Button(action: { audio.cycleLoopMode() }) {
                    Image(systemName: audio.loopMode.symbolName)
                        .font(.system(size: compact ? 15 : 17, weight: .medium))
                        .foregroundColor(.white.opacity(0.76))
                        .frame(width: 36, height: 36)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: { audio.playPrevious() }) {
                    Image(systemName: "backward.fill")
                        .font(.system(size: compact ? 24 : 28))
                        .foregroundColor(.white)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: { audio.togglePlayPause() }) {
                    Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: compact ? 36 : 44))
                        .foregroundColor(.white)
                        .offset(x: audio.isPlaying ? 0 : 2)
                        .frame(width: 56, height: 56)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: { audio.playNext(manual: true) }) {
                    Image(systemName: "forward.fill")
                        .font(.system(size: compact ? 24 : 28))
                        .foregroundColor(.white)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: cycleSleepTimer) {
                    if audio.sleepMinutesLeft > 0 {
                        Text("\(audio.sleepMinutesLeft)m")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundColor(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Color.white.opacity(0.18), in: Capsule())
                    } else {
                        Image(systemName: "timer")
                            .font(.system(size: compact ? 15 : 17, weight: .medium))
                            .foregroundColor(.white.opacity(0.76))
                            .frame(width: 36, height: 36)
                    }
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 4)
            .zIndex(10)

            Spacer(minLength: 0)

            bottomPanelBar
                .zIndex(10)
        }
    }

    /// 音质徽标胶囊与正下方弹性展开的 6 档液态玻璃音质切换浮层（不挤占排版、不遮挡封面标题）。
    private var qualityPillButton: some View {
        VStack(spacing: 0) {
            Button(action: {
                withAnimation(.spring(response: 0.30, dampingFraction: 0.76)) {
                    showQualityPicker.toggle()
                }
            }) {
                HStack(spacing: 5) {
                    Text(audio.qualityLabel)
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(.white.opacity(0.86))
                        .lineLimit(1)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8.5, weight: .bold))
                        .foregroundColor(.white.opacity(0.72))
                        .rotationEffect(.degrees(showQualityPicker ? 180 : 0))
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 3.5)
                .background(Color.white.opacity(showQualityPicker ? 0.16 : 0.08), in: Capsule())
                .overlay(Capsule().stroke(Color.white.opacity(0.24), lineWidth: 0.65))
            }
            .buttonStyle(.plain)
        }
        .overlay(alignment: .top) {
            if showQualityPicker {
                qualityPickerPopover
                    .offset(y: 28)
                    .transition(.scale(scale: 0.88, anchor: .top).combined(with: .opacity))
            }
        }
    }

    private var qualityPickerPopover: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("选择播放音质")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(.white.opacity(0.55))
                .padding(.horizontal, 10)
                .padding(.top, 3)
                .padding(.bottom, 4)

            ForEach(AudioQualityTier.allTiers) { tier in
                let isSelected = audio.preferredQuality == tier.id
                Button(action: {
                    withAnimation(.spring(response: 0.24, dampingFraction: 0.80)) {
                        showQualityPicker = false
                    }
                    Task { await audio.switchQuality(to: tier.id) }
                }) {
                    HStack(spacing: 8) {
                        if isSelected {
                            Circle()
                                .fill(Color.white)
                                .frame(width: 5.5, height: 5.5)
                        }
                        Text(tier.title)
                            .font(.system(size: 12.5, weight: isSelected ? .semibold : .medium))
                            .foregroundColor(.white.opacity(isSelected ? 0.98 : 0.86))
                        Spacer()
                        Text(tier.badge)
                            .font(.system(size: 10.5, weight: .medium).monospacedDigit())
                            .foregroundColor(.white.opacity(0.52))
                    }
                    .padding(.horizontal, 10)
                    .frame(height: 28)
                    .background(
                        isSelected ? Color.white.opacity(0.14) : Color.clear,
                        in: IosSquircleShape(radius: 9)
                    )
                    .contentShape(IosSquircleShape(radius: 9))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(6)
        .frame(width: 214)
        .codaLiquidGlass(in: IosSquircleShape(radius: 16), interactive: false, isOverlay: true)
    }

    private func compactTrackHeader(song: SongModel, compact: Bool) -> some View {
        HStack(spacing: 12) {
            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 10)
                .frame(width: compact ? 42 : 48, height: compact ? 42 : 48)
                .clipShape(IosSquircleShape(radius: 10))
                .shadow(color: .black.opacity(0.28), radius: 8, y: 4)
                .onTapGesture { panel = .artwork }

            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(.system(size: compact ? 15 : 17, weight: .bold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Text(song.artistText)
                    .font(.system(size: compact ? 12 : 13.5))
                    .foregroundColor(.white.opacity(0.68))
                    .lineLimit(1)
            }
            .onTapGesture { panel = .artwork }

            Spacer()

            Button(action: { audio.toggleFavorite(song) }) {
                Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                    .font(.system(size: 19))
                    .foregroundColor(audio.isFavorite(song) ? Color(red: 0.98, green: 0.18, blue: 0.28) : .white.opacity(0.84))
            }
            .buttonStyle(.plain)
        }
        .gesture(artworkDismissGesture)
    }

    private func compactFooterControls(compact: Bool) -> some View {
        let displayedPos = scrubbingMs ?? audio.positionMs
        let duration = max(audio.durationMs, 1000)

        return VStack(spacing: 10) {
            FluidScrubberBar(
                progress: Double(displayedPos) / Double(duration),
                onScrubChanged: { scrubbingMs = Int($0 * Double(duration)) },
                onScrubEnded: { frac in
                    let target = Int(frac * Double(duration))
                    scrubbingMs = nil
                    audio.seek(toMs: target)
                }
            )

            HStack {
                Button(action: { audio.playPrevious() }) {
                    Image(systemName: "backward.fill").font(.system(size: 20)).foregroundColor(.white)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: { audio.togglePlayPause() }) {
                    Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: 28))
                        .foregroundColor(.white)
                }
                .buttonStyle(.plain)

                Spacer()

                Button(action: { audio.playNext(manual: true) }) {
                    Image(systemName: "forward.fill").font(.system(size: 20)).foregroundColor(.white)
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, compact ? 24 : 44)

            bottomPanelBar
        }
    }

    private var bottomPanelBar: some View {
        let commentBadge = MusicFormatters.formatCommentCountCompact(total: audio.commentTotalCount)
        return HStack {
            HStack(spacing: 6) {
                Image(systemName: "hifispeaker.fill")
                    .font(.system(size: 12))
                Text("原生音频")
                    .font(.system(size: 11.5, weight: .medium))
            }
            .foregroundColor(.white.opacity(0.72))

            Spacer()

            HStack(spacing: 10) {
                panelSwitchBtn(icon: "bubble.left", target: .comments, badge: commentBadge)
                panelSwitchBtn(icon: "list.bullet", target: .queue, badge: "")
                panelSwitchBtn(icon: "quote.bubble", target: .lyrics, badge: "")
            }
        }
    }

    private func panelSwitchBtn(icon: String, target: NowPlayingSubPanel, badge: String) -> some View {
        let active = panel == target
        return Button(action: {
            showQualityPicker = false
            withAnimation(.easeInOut(duration: 0.2)) {
                panel = (panel == target) ? .artwork : target
            }
        }) {
            ZStack(alignment: .topTrailing) {
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .medium))
                    .foregroundColor(active ? .white : .white.opacity(0.68))
                    .frame(width: 34, height: 32)
                    .background(
                        active ? Color.white.opacity(0.22) : Color.clear,
                        in: IosSquircleShape(radius: 9)
                    )

                if !badge.isEmpty {
                    Text(badge)
                        .font(.system(size: 8.5, weight: .bold).monospacedDigit())
                        .foregroundColor(.white)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(Color.white.opacity(0.26), in: Capsule())
                        .overlay(Capsule().stroke(Color.white.opacity(0.22), lineWidth: 0.5))
                        .offset(x: 9, y: -5)
                }
            }
        }
        .buttonStyle(.plain)
    }

    private func cycleSleepTimer() {
        let idx = sleepPresets.firstIndex(of: audio.sleepMinutesLeft) ?? 0
        let next = sleepPresets[(idx + 1) % sleepPresets.count]
        audio.setSleepTimer(minutes: next)
    }
}
