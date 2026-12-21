// Apple 全端悬浮液态玻璃胶囊迷你播放条视图。

import SwiftUI

struct FloatingMiniBarView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let song: SongModel
    let compact: Bool
    let isWide: Bool
    let primaryInk: Color
    let secondaryInk: Color
    let onTapOpen: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 10)
                .frame(width: compact ? 36 : 42, height: compact ? 36 : 42)
                .shadow(color: Color.black.opacity(0.2), radius: 6, y: 2)

            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(.system(size: compact ? 13 : 14, weight: .semibold))
                    .foregroundColor(primaryInk)
                    .lineLimit(1)
                Text(song.artistText)
                    .font(.system(size: 11.5))
                    .foregroundColor(secondaryInk)
                    .lineLimit(1)
            }

            if isWide {
                let frac = audio.durationMs > 0 ? Double(audio.positionMs) / Double(audio.durationMs) : 0
                GeometryReader { barGeo in
                    ZStack(alignment: .leading) {
                        Capsule().fill(primaryInk.opacity(0.14)).frame(height: 4)
                        Capsule()
                            .fill(primaryInk.opacity(0.62))
                            .frame(width: max(4, barGeo.size.width * CGFloat(min(max(frac, 0), 1))), height: 4)
                    }
                    .frame(maxHeight: .infinity)
                }
                .frame(height: 16)
                .padding(.horizontal, 12)
            } else {
                Spacer()
            }

            HStack(spacing: compact ? 4 : 8) {
                if !compact {
                    Button(action: { audio.playPrevious() }) {
                        Image(systemName: "backward.fill")
                            .font(.system(size: 15))
                            .foregroundColor(primaryInk)
                            .frame(width: 32, height: 32)
                    }
                    .buttonStyle(.plain)
                }

                Button(action: { audio.togglePlayPause() }) {
                    Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: 18))
                        .foregroundColor(primaryInk)
                        .offset(x: audio.isPlaying ? 0 : 1.5)
                        .frame(width: 34, height: 34)
                }
                .buttonStyle(.plain)

                Button(action: { audio.playNext(manual: true) }) {
                    Image(systemName: "forward.fill")
                        .font(.system(size: 15))
                        .foregroundColor(primaryInk)
                        .frame(width: 32, height: 32)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, 14)
        .frame(maxWidth: isWide ? 820 : .infinity)
        .frame(height: compact ? 54 : 60)
        .codaLiquidGlass(in: Capsule(), interactive: true)
        .onTapGesture(perform: onTapOpen)
    }
}
