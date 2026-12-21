// Apple 全端影院级正在播放主视图：极简抓手条、多层封面流体光斑、细轨无圆点进度条与大封面主舞台。

import SwiftUI

struct NowPlayingSheetView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Environment(\.dismiss) private var dismiss
    @State private var panel: NowPlayingSubPanel = .lyrics
    @State private var scrubbingMs: Int?

    private let sleepPresets = [0, 15, 30, 60]

    var body: some View {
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

                VStack(spacing: compact ? 8 : 14) {
                    Button(action: { dismiss() }) {
                        Capsule()
                            .fill(Color.white.opacity(0.36))
                            .frame(width: 40, height: 5)
                            .padding(.vertical, 6)
                    }
                    .buttonStyle(.plain)

                    if isWide {
                        HStack(spacing: 42) {
                            playerDeckColumn(compact: false, artworkSize: min(geo.size.width * 0.36, 360))
                                .frame(maxWidth: 400)

                            NowPlayingSideColumnView(panel: panel, compact: false, cursor: cursor, accent: palette.accent)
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

                            NowPlayingSideColumnView(panel: panel, compact: compact, cursor: cursor, accent: palette.accent)

                            compactFooterControls(compact: compact)
                        }
                        .padding(.horizontal, compact ? 16 : 24)
                        .padding(.bottom, compact ? 10 : 18)
                    }
                }
                .padding(.top, compact ? 6 : 10)
            }
        }
        #if os(macOS)
        .frame(minWidth: 780, minHeight: 560)
        #endif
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
                    .overlay(
                        RoundedRectangle(cornerRadius: compact ? 16 : 20, style: .continuous)
                            .stroke(Color.white.opacity(0.14), lineWidth: 0.8)
                    )
                    .shadow(color: Color.black.opacity(0.45), radius: 28, y: 16)
                    .scaleEffect(audio.isPlaying ? 1.0 : 0.88)
                    .animation(.spring(response: 0.42, dampingFraction: 0.78), value: audio.isPlaying)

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
                    Text(audio.qualityLabel.components(separatedBy: " · ").first ?? audio.qualityLabel)
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundColor(.white.opacity(0.78))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 2)
                        .background(Color.white.opacity(0.06), in: Capsule())
                        .overlay(Capsule().stroke(Color.white.opacity(0.22), lineWidth: 0.65))
                    Spacer()
                    Text("-\(MusicFormatters.formatDuration(ms: remain))")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundColor(.white.opacity(0.62))
                }
            }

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

            Spacer(minLength: 0)

            bottomPanelBar
        }
    }

    private func compactTrackHeader(song: SongModel, compact: Bool) -> some View {
        HStack(spacing: 12) {
            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 10)
                .frame(width: compact ? 42 : 48, height: compact ? 42 : 48)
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
        HStack {
            HStack(spacing: 6) {
                Image(systemName: "hifispeaker.fill")
                    .font(.system(size: 12))
                Text("原生音频")
                    .font(.system(size: 11.5, weight: .medium))
            }
            .foregroundColor(.white.opacity(0.72))

            Spacer()

            HStack(spacing: 8) {
                panelSwitchBtn(icon: "bubble.left", target: .comments)
                panelSwitchBtn(icon: "list.bullet", target: .queue)
                panelSwitchBtn(icon: "quote.bubble", target: .lyrics)
            }
        }
    }

    private func panelSwitchBtn(icon: String, target: NowPlayingSubPanel) -> some View {
        let active = panel == target
        return Button(action: {
            withAnimation(.easeInOut(duration: 0.2)) {
                panel = (panel == target) ? .artwork : target
            }
        }) {
            Image(systemName: icon)
                .font(.system(size: 15, weight: .medium))
                .foregroundColor(active ? .white : .white.opacity(0.68))
                .frame(width: 34, height: 32)
                .background(active ? Color.white.opacity(0.22) : Color.clear, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(.plain)
    }

    private func cycleSleepTimer() {
        let idx = sleepPresets.firstIndex(of: audio.sleepMinutesLeft) ?? 0
        let next = sleepPresets[(idx + 1) % sleepPresets.count]
        audio.setSleepTimer(minutes: next)
    }
}
