// Apple 全端 3D Cover Flow 封面流视图（支持异步封面与倒影，向 iPod touch 横屏经典翻阅体验致敬）。

import SwiftUI

struct CoverFlowView: View {
    @Environment(\.colorScheme) private var colorScheme
    let tracks: [SongModel]
    let onSelectIndex: (Int) -> Void

    private var primaryInk: Color { colorScheme == .light ? Color(red: 0.09, green: 0.10, blue: 0.14) : .white }
    private var secondaryInk: Color { colorScheme == .light ? Color(red: 0.35, green: 0.38, blue: 0.45) : .white.opacity(0.62) }

    var body: some View {
        if tracks.isEmpty {
            VStack(spacing: 10) {
                Image(systemName: "opticaldisc")
                    .font(.largeTitle)
                    .foregroundColor(secondaryInk)
                Text("导入本地音乐或连接 Bridge 后体验 3D Cover Flow")
                    .font(.subheadline)
                    .foregroundColor(secondaryInk)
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
                                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 18)
                                    .frame(width: 170, height: 170)
                                    .rotation3DEffect(.degrees(angle), axis: (x: 0, y: 1, z: 0))
                                    .shadow(color: Color.black.opacity(colorScheme == .light ? 0.18 : 0.45), radius: 14, y: 8)

                                Text(song.title)
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(primaryInk)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(.caption2)
                                    .foregroundColor(secondaryInk)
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
}

private extension Double {
    func clamped(to range: ClosedRange<Double>) -> Double {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
