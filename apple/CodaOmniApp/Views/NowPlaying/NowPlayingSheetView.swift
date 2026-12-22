// Apple 全端 Apple Music 风格正在播放主视图：保留顶部防误触收起抓手条、封面与歌词平滑形变、全屏评论页与队列浮层。

import SwiftUI

private enum NowPlayingOverlayPanel {
    case queue
    case comments
}

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss
    var onDismiss: (() -> Void)? = nil

    @Namespace private var heroNamespace
    @State private var desktopPanel: NowPlayingSubPanel = .lyrics
    @State private var isLyricsMode = false
    @State private var mobileOverlay: NowPlayingOverlayPanel? = nil
    @State private var actionDockExpanded = false
    @State private var scrubbingMs: Int?
    @State private var showQualityPicker = false
    @State private var dragOffsetY: CGFloat = 0
    @State private var commentsDragY: CGFloat = 0

    private let sleepPresets = [0, 15, 30, 60]
    private let stageInk = AdaptiveContrastPalette.resolve(luminance: 0.12)

    private func closeStage() {
        showQualityPicker = false
        mobileOverlay = nil
        if let onDismiss { onDismiss() } else { dismiss() }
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
                    hasArtwork: audio.currentSong?.coverUrl != nil,
                    artworkUrl: audio.currentSong?.coverUrl
                )
                .onTapGesture {
                    if showQualityPicker {
                        withAnimation(.spring(response: 0.26, dampingFraction: 0.80)) {
                            showQualityPicker = false
                        }
                    }
                }

                if isWide {
                    VStack(spacing: 12) {
                        Button(action: closeStage) {
                            Capsule()
                                .fill(Color.white.opacity(0.36))
                                .frame(width: 40, height: 5)
                                .padding(.horizontal, 48)
                                .padding(.vertical, 8)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)

                        HStack(spacing: 42) {
                            playerDeckColumn(
                                compact: false,
                                artworkSize: min(geo.size.width * 0.36, 360),
                                isWide: true
                            )
                            .frame(maxWidth: 400)

                            NowPlayingSideColumnView(
                                panel: desktopPanel,
                                compact: false,
                                cursor: cursor,
                                accent: .white
                            )
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                        .padding(.horizontal, 28)
                        .padding(.bottom, 16)
                    }
                    .padding(.top, 10)
                } else {
                    // 移动端保留顶部收起抓手条（防与系统返回/左滑切歌误触）+ 封面与歌词平滑形变
                    VStack(spacing: compact ? 8 : 12) {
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

                        if isLyricsMode {
                            if let song = audio.currentSong {
                                compactTrackHeader(song: song, compact: compact)
                            }
                            LyricsStageView(compact: compact, cursor: cursor)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                .transition(.move(edge: .bottom).combined(with: .opacity))
                        } else {
                            artworkHeroSection(
                                compact: compact,
                                artworkSize: min(geo.size.width - (compact ? 44 : 58), compact ? 220 : 332),
                                screenWidth: geo.size.width
                            )
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }

                        persistentMobilePlaybackDeck(compact: compact)
                    }
                    .padding(.horizontal, compact ? 16 : 24)
                    .padding(.top, max(geo.safeAreaInsets.top, compact ? 8 : 12))
                    .padding(.bottom, max(geo.safeAreaInsets.bottom, compact ? 12 : 18))
                    .blur(radius: mobileOverlay == .queue ? 14 : 0)
                    .animation(.spring(response: 0.46, dampingFraction: 0.84), value: isLyricsMode)
                    .simultaneousGesture(mobileEdgeBackGesture)

                    // 待播队列上浮液态玻璃面板（仅关闭队列，不退出播放大屏）
                    if mobileOverlay == .queue {
                        Color.black.opacity(0.52)
                            .ignoresSafeArea()
                            .onTapGesture {
                                withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) {
                                    mobileOverlay = nil
                                }
                            }
                            .transition(.opacity)
                            .zIndex(40)

                        VStack(spacing: 0) {
                            Spacer(minLength: max(geo.safeAreaInsets.top + 36, 68))
                            NowPlayingSideColumnView(
                                panel: .queue,
                                compact: compact,
                                cursor: cursor,
                                accent: .white,
                                onClose: {
                                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) {
                                        mobileOverlay = nil
                                    }
                                }
                            )
                            .padding(.horizontal, 16)
                            .padding(.vertical, 14)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .background(Color(red: 0.08, green: 0.09, blue: 0.12).opacity(0.84), in: IosSquircleShape(radius: 26))
                            .codaLiquidGlass(in: IosSquircleShape(radius: 26), interactive: false, isOverlay: true)
                            .padding(.horizontal, 10)
                            .padding(.bottom, max(geo.safeAreaInsets.bottom, 10))
                        }
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                        .zIndex(45)
                    }

                    // 全屏沉浸式歌曲评论页（禁止半屏）：顶部收起抓手条/下拉仅关闭评论，绝不退出播放大屏
                    if mobileOverlay == .comments {
                        let cmtDrag = max(0, commentsDragY)
                        ZStack {
                            FluidAmbientBackground(
                                palette: palette,
                                isLowMemory: DeviceProfile.isLowMemoryDevice,
                                hasArtwork: audio.currentSong?.coverUrl != nil,
                                artworkUrl: audio.currentSong?.coverUrl
                            )
                            Color(red: 0.05, green: 0.055, blue: 0.08).opacity(0.74).ignoresSafeArea()

                            VStack(spacing: 8) {
                                Button(action: {
                                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) {
                                        mobileOverlay = nil
                                        commentsDragY = 0
                                    }
                                }) {
                                    Capsule()
                                        .fill(Color.white.opacity(0.42))
                                        .frame(width: 40, height: 5)
                                        .padding(.horizontal, 48)
                                        .padding(.vertical, 8)
                                        .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .simultaneousGesture(commentsDismissGesture)

                                NowPlayingSideColumnView(
                                    panel: .comments,
                                    compact: compact,
                                    cursor: cursor,
                                    accent: .white,
                                    onClose: {
                                        withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) {
                                            mobileOverlay = nil
                                            commentsDragY = 0
                                        }
                                    }
                                )
                            }
                            .padding(.horizontal, compact ? 16 : 20)
                            .padding(.top, max(geo.safeAreaInsets.top, compact ? 8 : 12))
                            .padding(.bottom, max(geo.safeAreaInsets.bottom, compact ? 12 : 16))
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .clipShape(IosSquircleShape(radius: min(cmtDrag / 6.0, 32.0)))
                        .scaleEffect(1.0 - min(cmtDrag / 1800.0, 0.06))
                        .offset(y: cmtDrag)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                        .zIndex(50)
                    }
                }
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
            desktopPanel = .lyrics
            isLyricsMode = ShowcaseLaunchOptions.openNowPlayingOnLaunch
            mobileOverlay = nil
        }
    }

    private var mobileEdgeBackGesture: some Gesture {
        DragGesture(minimumDistance: 20)
            .onEnded { value in
                guard value.startLocation.x < 34, value.translation.width > 64, abs(value.translation.height) < 90 else {
                    return
                }
                if showQualityPicker {
                    withAnimation(.spring(response: 0.26, dampingFraction: 0.82)) { showQualityPicker = false }
                } else if mobileOverlay != nil {
                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) { mobileOverlay = nil }
                } else if isLyricsMode {
                    withAnimation(.spring(response: 0.46, dampingFraction: 0.84)) { isLyricsMode = false }
                } else {
                    closeStage()
                }
            }
    }

    private var grabberDismissGesture: some Gesture {
        DragGesture(minimumDistance: 6)
            .onChanged { value in
                if value.translation.height > 0 { dragOffsetY = value.translation.height }
            }
            .onEnded { value in
                if dragOffsetY > 120 || value.predictedEndTranslation.height > 260 {
                    withAnimation(.easeOut(duration: 0.20)) { dragOffsetY = 0; closeStage() }
                } else {
                    withAnimation(.spring(response: 0.36, dampingFraction: 0.80)) { dragOffsetY = 0 }
                }
            }
    }

    private var commentsDismissGesture: some Gesture {
        DragGesture(minimumDistance: 6)
            .onChanged { value in
                if value.translation.height > 0 { commentsDragY = value.translation.height }
            }
            .onEnded { value in
                if commentsDragY > 110 || value.predictedEndTranslation.height > 240 {
                    withAnimation(.easeOut(duration: 0.20)) { commentsDragY = 0; mobileOverlay = nil }
                } else {
                    withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) { commentsDragY = 0 }
                }
            }
    }

    private func artworkDismissGesture(screenWidth: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 16)
            .onChanged { value in
                let dy = value.translation.height
                let dx = abs(value.translation.width)
                if dy > 0 && dy > dx * 1.2 {
                    dragOffsetY = dy
                }
            }
            .onEnded { value in
                let dx = value.translation.width
                let dy = value.translation.height
                let inSafeCenter = value.startLocation.x > 44 && value.startLocation.x < (screenWidth - 44)
                if dragOffsetY < 10 && inSafeCenter && abs(dx) > 64 && abs(dx) > abs(dy) * 1.3 {
                    if dx < 0 { audio.playNext(manual: true) } else { audio.playPrevious() }
                    return
                }
                if dragOffsetY > 120 || value.predictedEndTranslation.height > 260 {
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
    }

    private func artworkHeroSection(compact: Bool, artworkSize: CGFloat, screenWidth: CGFloat) -> some View {
        VStack(spacing: compact ? 14 : 20) {
            Spacer(minLength: 4)
            if let song = audio.currentSong {
                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: compact ? 16 : 22)
                    .frame(width: artworkSize, height: artworkSize)
                    .clipShape(IosSquircleShape(radius: compact ? 16 : 22))
                    .overlay(
                        IosSquircleShape(radius: compact ? 16 : 22)
                            .stroke(Color.white.opacity(0.18), lineWidth: 0.8)
                    )
                    .matchedGeometryEffect(id: "npCoverHero", in: heroNamespace)
                    .shadow(color: Color.black.opacity(0.45), radius: 26, y: 14)
                    .scaleEffect(audio.isPlaying ? 1.0 : 0.92)
                    .animation(.spring(response: 0.42, dampingFraction: 0.78), value: audio.isPlaying)
                    .onTapGesture {
                        showQualityPicker = false
                        withAnimation(.spring(response: 0.46, dampingFraction: 0.84)) {
                            isLyricsMode = true
                        }
                    }
                    .gesture(artworkDismissGesture(screenWidth: screenWidth))

                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(song.title)
                            .font(.system(size: compact ? 18 : 22, weight: .bold))
                            .foregroundColor(.white)
                            .lineLimit(1)
                        Text(song.artistText)
                            .font(.system(size: compact ? 13.5 : 15))
                            .foregroundColor(.white.opacity(0.72))
                            .lineLimit(1)
                    }
                    .matchedGeometryEffect(id: "npTitleHero", in: heroNamespace)

                    Spacer()

                    Button(action: { audio.toggleFavorite(song) }) {
                        Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                            .font(.system(size: 20, weight: .semibold))
                            .foregroundColor(audio.isFavorite(song) ? Color(red: 0.98, green: 0.18, blue: 0.28) : .white.opacity(0.90))
                            .padding(6)
                    }
                    .buttonStyle(.plain)
                }
            }
            Spacer(minLength: 4)
        }
    }

    private func compactTrackHeader(song: SongModel, compact: Bool) -> some View {
        HStack(spacing: 12) {
            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 11)
                .frame(width: compact ? 44 : 52, height: compact ? 44 : 52)
                .clipShape(IosSquircleShape(radius: 11))
                .matchedGeometryEffect(id: "npCoverHero", in: heroNamespace)
                .shadow(color: .black.opacity(0.28), radius: 8, y: 4)
                .onTapGesture {
                    withAnimation(.spring(response: 0.46, dampingFraction: 0.84)) {
                        isLyricsMode = false
                    }
                }

            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(.system(size: compact ? 15 : 17, weight: .bold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Text(song.artistText)
                    .font(.system(size: compact ? 12 : 13.5))
                    .foregroundColor(.white.opacity(0.72))
                    .lineLimit(1)
            }
            .matchedGeometryEffect(id: "npTitleHero", in: heroNamespace)
            .onTapGesture {
                withAnimation(.spring(response: 0.46, dampingFraction: 0.84)) {
                    isLyricsMode = false
                }
            }

            Spacer()

            Button(action: { audio.toggleFavorite(song) }) {
                Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                    .font(.system(size: 19, weight: .semibold))
                    .foregroundColor(audio.isFavorite(song) ? Color(red: 0.98, green: 0.18, blue: 0.28) : .white.opacity(0.88))
            }
            .buttonStyle(.plain)
        }
    }

    private func persistentMobilePlaybackDeck(compact: Bool) -> some View {
        let displayedPos = scrubbingMs ?? audio.positionMs
        let duration = max(audio.durationMs, 1000)
        let progress = Double(displayedPos) / Double(duration)
        let remain = max(0, audio.durationMs - displayedPos)

        return VStack(spacing: isLyricsMode ? 10 : (compact ? 12 : 16)) {
            VStack(spacing: 4) {
                FluidScrubberBar(
                    progress: progress,
                    onScrubChanged: { scrubbingMs = Int($0 * Double(duration)) },
                    onScrubEnded: { frac in
                        let target = Int(frac * Double(duration))
                        scrubbingMs = nil
                        audio.seek(toMs: target)
                    }
                )

                HStack {
                    Text(MusicFormatters.formatDuration(ms: displayedPos))
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.66))
                    Spacer()
                    NowPlayingQualityButton(showQualityPicker: $showQualityPicker)
                    Spacer()
                    Text("-\(MusicFormatters.formatDuration(ms: remain))")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.66))
                }
            }
            .zIndex(30)

            NowPlayingTransportRow(compact: compact, onCycleSleepTimer: cycleSleepTimer)
            mobileBottomPanelBar
        }
    }

    private func playerDeckColumn(compact: Bool, artworkSize: CGFloat, isWide: Bool) -> some View {
        let displayedPos = scrubbingMs ?? audio.positionMs
        let duration = max(audio.durationMs, 1000)
        let progress = Double(displayedPos) / Double(duration)
        let remain = max(0, audio.durationMs - displayedPos)

        return VStack(spacing: 20) {
            Spacer(minLength: 0)
            if let song = audio.currentSong {
                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 20)
                    .frame(width: artworkSize, height: artworkSize)
                    .clipShape(IosSquircleShape(radius: 20))
                    .overlay(IosSquircleShape(radius: 20).stroke(Color.white.opacity(0.18), lineWidth: 0.8))
                    .shadow(color: Color.black.opacity(0.45), radius: 28, y: 16)
                    .scaleEffect(audio.isPlaying ? 1.0 : 0.88)
                    .animation(.spring(response: 0.42, dampingFraction: 0.78), value: audio.isPlaying)

                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(song.title)
                            .font(.system(size: 22, weight: .bold))
                            .foregroundColor(.white)
                            .lineLimit(1)
                        Text(song.artistText)
                            .font(.system(size: 15))
                            .foregroundColor(.white.opacity(0.72))
                            .lineLimit(1)
                    }
                    Spacer()
                    Button(action: { audio.toggleFavorite(song) }) {
                        Image(systemName: audio.isFavorite(song) ? "heart.fill" : "heart")
                            .font(.system(size: 20, weight: .semibold))
                            .foregroundColor(audio.isFavorite(song) ? Color(red: 0.98, green: 0.18, blue: 0.28) : .white.opacity(0.88))
                            .padding(6)
                    }
                    .buttonStyle(.plain)
                }
            }

            VStack(spacing: 4) {
                FluidScrubberBar(
                    progress: progress,
                    onScrubChanged: { scrubbingMs = Int($0 * Double(duration)) },
                    onScrubEnded: { frac in
                        let target = Int(frac * Double(duration))
                        scrubbingMs = nil
                        audio.seek(toMs: target)
                    }
                )
                HStack {
                    Text(MusicFormatters.formatDuration(ms: displayedPos))
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.66))
                    Spacer()
                    NowPlayingQualityButton(showQualityPicker: $showQualityPicker)
                    Spacer()
                    Text("-\(MusicFormatters.formatDuration(ms: remain))")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.66))
                }
            }
            .zIndex(30)

            NowPlayingTransportRow(compact: compact, onCycleSleepTimer: cycleSleepTimer)
            Spacer(minLength: 0)
            if isWide { desktopBottomPanelBar }
        }
    }

    private var mobileBottomPanelBar: some View {
        let commentBadge = MusicFormatters.formatCommentCountCompact(total: audio.commentTotalCount)
        return ZStack {
            // 左侧歌词按钮（与右侧功能球严格几何对称）
            HStack {
                NowPlayingDockIconButton(icon: "quote.bubble.fill", active: isLyricsMode && mobileOverlay == nil, badge: "") {
                    showQualityPicker = false
                    withAnimation(.spring(response: 0.46, dampingFraction: 0.84)) {
                        actionDockExpanded = false
                        mobileOverlay = nil
                        isLyricsMode.toggle()
                    }
                }
                Spacer()
            }

            // 正中音频输出胶囊（100% 像素居中，展开右侧黏性菜单时丝滑柔隐退让）
            HStack(spacing: 6) {
                Image(systemName: "hifispeaker.fill").font(.system(size: 12))
                Text(audio.audioOutputDeviceName)
                    .font(.system(size: 11.5, weight: .medium))
                    .lineLimit(1)
            }
            .foregroundColor(.white.opacity(0.86))
            .padding(.horizontal, 13)
            .padding(.vertical, 6)
            .background(Color.white.opacity(0.11), in: Capsule())
            .opacity(actionDockExpanded ? 0 : 1)
            .scaleEffect(actionDockExpanded ? 0.86 : 1)
            .animation(.spring(response: 0.34, dampingFraction: 0.82), value: actionDockExpanded)

            // 右侧水状黏性 Metaball 展开功能球（评论 + 待播队列）
            HStack {
                Spacer()
                LiquidViscousActionDock(
                    expanded: $actionDockExpanded,
                    commentBadge: commentBadge,
                    commentsActive: mobileOverlay == .comments,
                    queueActive: mobileOverlay == .queue,
                    onOpenComments: { openMobileOverlay(.comments) },
                    onOpenQueue: { openMobileOverlay(.queue) }
                )
            }
        }
        .frame(height: 54)
    }

    private func openMobileOverlay(_ target: NowPlayingOverlayPanel) {
        showQualityPicker = false
        withAnimation(.spring(response: 0.34, dampingFraction: 0.84)) {
            actionDockExpanded = false
            mobileOverlay = target
        }
    }

    private var desktopBottomPanelBar: some View {
        let commentBadge = MusicFormatters.formatCommentCountCompact(total: audio.commentTotalCount)
        return HStack {
            HStack(spacing: 6) {
                Image(systemName: "hifispeaker.fill").font(.system(size: 12))
                Text(audio.audioOutputDeviceName).font(.system(size: 11.5, weight: .medium)).lineLimit(1)
            }
            .foregroundColor(stageInk.secondaryInk)
            Spacer()
            HStack(spacing: 10) {
                NowPlayingDockIconButton(icon: "ellipsis.bubble.fill", active: desktopPanel == .comments, badge: commentBadge) {
                    withAnimation(.easeInOut(duration: 0.2)) { desktopPanel = desktopPanel == .comments ? .lyrics : .comments }
                }
                NowPlayingDockIconButton(icon: "list.bullet", active: desktopPanel == .queue, badge: "") {
                    withAnimation(.easeInOut(duration: 0.2)) { desktopPanel = desktopPanel == .queue ? .lyrics : .queue }
                }
                NowPlayingDockIconButton(icon: "quote.bubble.fill", active: desktopPanel == .lyrics, badge: "") {
                    withAnimation(.easeInOut(duration: 0.2)) { desktopPanel = .lyrics }
                }
            }
        }
    }

    private func cycleSleepTimer() {
        let idx = sleepPresets.firstIndex(of: audio.sleepMinutesLeft) ?? 0
        audio.setSleepTimer(minutes: sleepPresets[(idx + 1) % sleepPresets.count])
    }
}
