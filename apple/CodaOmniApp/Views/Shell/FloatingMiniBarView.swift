// Apple 全端悬浮液态玻璃胶囊迷你播放条视图：支持空态守护提示、实时进度微轨、播放控制与待播列表抽屉入口。

import SwiftUI

struct FloatingMiniBarView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let song: SongModel?
    let compact: Bool
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onTapOpen: () -> Void
    let onOpenQueue: () -> Void

    var body: some View {
        HStack(spacing: compact ? 9 : 12) {
            if let song {
                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 8.5)
                    .frame(width: compact ? 34 : 36, height: compact ? 34 : 36)
                    .clipShape(IosSquircleShape(radius: 8.5))
                    .shadow(color: Color.black.opacity(0.18), radius: 5, y: 2)
            } else {
                ZStack {
                    IosSquircleShape(radius: 8.5)
                        .fill(spec.inputBg)
                        .frame(width: compact ? 34 : 36, height: compact ? 34 : 36)
                    Image(systemName: "music.note")
                        .font(.system(size: compact ? 14 : 15.5, weight: .bold))
                        .foregroundColor(spec.secondaryInk)
                        .codaIconFilmGrain(opacity: 0.18)
                }
            }

            VStack(alignment: .leading, spacing: 2) {
                Text(song?.title ?? "暂无正在播放")
                    .font(.system(size: compact ? 13 : 14, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(1)
                Text(song?.artistText ?? "从主页或搜索选择一首音乐")
                    .font(.system(size: 11.5))
                    .foregroundColor(spec.secondaryInk)
                    .lineLimit(1)
            }

            if isWide {
                let frac = (song != nil && audio.durationMs > 0)
                    ? Double(audio.positionMs) / Double(audio.durationMs)
                    : 0
                GeometryReader { barGeo in
                    ZStack(alignment: .leading) {
                        Capsule().fill(spec.primaryInk.opacity(0.14)).frame(height: 4)
                        Capsule()
                            .fill(spec.primaryInk.opacity(song != nil ? 0.68 : 0.20))
                            .frame(width: max(4, barGeo.size.width * CGFloat(min(max(frac, 0), 1))), height: 4)
                    }
                    .frame(maxHeight: .infinity)
                }
                .frame(height: 16)
                .padding(.horizontal, 12)
            } else {
                Spacer(minLength: 0)
            }

            HStack(spacing: compact ? 2 : 6) {
                if !compact {
                    Button(action: { audio.playPrevious() }) {
                        Image(systemName: "backward.fill")
                            .font(.system(size: 14.5))
                            .foregroundColor(spec.primaryInk.opacity(song != nil ? 1.0 : 0.45))
                            .codaIconFilmGrain(opacity: 0.19)
                            .frame(width: 28, height: 28)
                    }
                    .buttonStyle(.plain)
                }

                Button(action: { audio.togglePlayPause() }) {
                    Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: 17))
                        .foregroundColor(spec.primaryInk.opacity(song != nil ? 1.0 : 0.55))
                        .codaIconFilmGrain(opacity: 0.21)
                        .offset(x: audio.isPlaying ? 0 : 1.5)
                        .frame(width: 32, height: 32)
                }
                .buttonStyle(.plain)

                Button(action: { audio.playNext(manual: true) }) {
                    Image(systemName: "forward.fill")
                        .font(.system(size: 14.5))
                        .foregroundColor(spec.primaryInk.opacity(song != nil ? 1.0 : 0.45))
                        .codaIconFilmGrain(opacity: 0.19)
                        .frame(width: 28, height: 28)
                }
                .buttonStyle(.plain)

                Button(action: onOpenQueue) {
                    ZStack(alignment: .topTrailing) {
                        Image(systemName: "list.bullet")
                            .font(.system(size: 14.5, weight: .bold))
                            .foregroundColor(spec.primaryInk.opacity(0.84))
                            .codaIconFilmGrain(opacity: 0.19)
                            .frame(width: 28, height: 28)
                        if !audio.queue.isEmpty {
                            Text("\(min(audio.queue.count, 99))")
                                .font(.system(size: 8, weight: .bold).monospacedDigit())
                                .foregroundColor(spec.accentForegroundInk)
                                .padding(.horizontal, 4)
                                .padding(.vertical, 1)
                                .background(spec.accentColor, in: Capsule())
                                .offset(x: 4, y: 1)
                        }
                    }
                }
                .buttonStyle(LiquidGlassButtonStyle())
                .accessibilityLabel("播放列表")
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, 13)
        .frame(maxWidth: isWide ? 660 : .infinity)
        .frame(height: compact ? 50 : 52)
        .codaLiquidGlass(in: Capsule(), interactive: true)
        .contentShape(Capsule())
        .onTapGesture(perform: onTapOpen)
    }
}
