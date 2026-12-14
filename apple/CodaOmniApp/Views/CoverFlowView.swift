// Apple 全端 3D Cover Flow 封面流视图（支持异步封面与倒影，向 iPod touch 横屏经典翻阅体验致敬）。

import SwiftUI

struct CoverFlowView: View {
    let tracks: [SongModel]
    let onSelectIndex: (Int) -> Void

    var body: some View {
        if tracks.isEmpty {
            VStack(spacing: 10) {
                Image(systemName: "opticaldisc")
                    .font(.largeTitle)
                    .foregroundColor(.white.opacity(0.5))
                Text("导入本地音乐或连接 Bridge 后体验 3D Cover Flow")
                    .font(.subheadline)
                    .foregroundColor(.white.opacity(0.7))
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 24) {
                    ForEach(Array(tracks.enumerated()), id: \.element.id) { idx, song in
                        GeometryReader { cardGeo in
                            let midX = cardGeo.frame(in: .global).midX
                            let angle = Double((midX - 180) / -10).clamped(to: -45...45)
                            VStack(spacing: 8) {
                                artworkView(song: song)
                                    .frame(width: 170, height: 170)
                                    .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                                    .rotation3DEffect(.degrees(angle), axis: (x: 0, y: 1, z: 0))
                                    .shadow(radius: 12)

                                Text(song.title)
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(.caption2)
                                    .foregroundColor(.white.opacity(0.62))
                                    .lineLimit(1)
                            }
                            .onTapGesture { onSelectIndex(idx) }
                        }
                        .frame(width: 176, height: 228)
                    }
                }
                .padding(.horizontal, 48)
                .padding(.vertical, 24)
            }
        }
    }

    @ViewBuilder
    private func artworkView(song: SongModel) -> some View {
        if let cover = song.coverUrl, let url = URL(string: cover) {
            AsyncImage(url: url) { phase in
                if case .success(let img) = phase {
                    img.resizable().scaledToFill()
                } else {
                    defaultGradientArtwork
                }
            }
        } else {
            defaultGradientArtwork
        }
    }

    private var defaultGradientArtwork: some View {
        LinearGradient(
            colors: [Color.pink.opacity(0.78), Color.indigo.opacity(0.82)],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
        .overlay(
            Image(systemName: "music.note")
                .font(.system(size: 44, weight: .semibold))
                .foregroundColor(.white.opacity(0.88))
        )
    }
}

private extension Double {
    func clamped(to range: ClosedRange<Double>) -> Double {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
