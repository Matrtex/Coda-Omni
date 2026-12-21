// Apple 全端 3D Cover Flow 封面流视图：带镜像渐隐倒影与景深立体旋转（向经典 iPod 横屏体验致敬）。

import SwiftUI

struct CoverFlowView: View {
    @Environment(\.colorScheme) private var colorScheme
    let tracks: [SongModel]
    let onSelectIndex: (Int) -> Void

    private var primaryInk: Color { colorScheme == .light ? Color(red: 0.08, green: 0.09, blue: 0.12) : .white }
    private var secondaryInk: Color { colorScheme == .light ? Color(red: 0.36, green: 0.39, blue: 0.45) : .white.opacity(0.62) }

    var body: some View {
        if tracks.isEmpty {
            VStack(spacing: 12) {
                Image(systemName: "opticaldisc")
                    .font(.system(size: 40))
                    .foregroundColor(secondaryInk)
                Text("导入本地音乐或连接 Bridge 后体验 3D Cover Flow")
                    .font(.system(size: 14))
                    .foregroundColor(secondaryInk)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            GeometryReader { outer in
                let centerX = outer.size.width / 2
                let side: CGFloat = outer.size.width >= 700 ? 220 : 186

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 22) {
                        ForEach(Array(tracks.enumerated()), id: \.element.id) { idx, song in
                            GeometryReader { cardGeo in
                                let midX = cardGeo.frame(in: .global).midX
                                let delta = midX - centerX
                                let angle = Double(delta / -8.5).clamped(to: -48...48)
                                let scale = max(0.84, 1.0 - abs(delta) / 900.0)

                                VStack(spacing: 10) {
                                    VStack(spacing: 2) {
                                        ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 18)
                                            .frame(width: side, height: side)
                                            .overlay(
                                                RoundedRectangle(cornerRadius: 18, style: .continuous)
                                                    .stroke(Color.white.opacity(0.18), lineWidth: 0.8)
                                            )
                                            .shadow(color: Color.black.opacity(colorScheme == .light ? 0.2 : 0.52), radius: 18, y: 10)

                                        // 镜像倒影渐隐层
                                        ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 18)
                                            .frame(width: side, height: side * 0.34)
                                            .scaleEffect(y: -1)
                                            .clipped()
                                            .opacity(colorScheme == .light ? 0.16 : 0.28)
                                            .mask(
                                                LinearGradient(
                                                    colors: [.black, .clear],
                                                    startPoint: .top,
                                                    endPoint: .bottom
                                                )
                                            )
                                    }
                                    .rotation3DEffect(.degrees(angle), axis: (x: 0, y: 1, z: 0), perspective: 0.55)
                                    .scaleEffect(scale)

                                    VStack(spacing: 3) {
                                        Text(song.title)
                                            .font(.system(size: 14, weight: .bold))
                                            .foregroundColor(primaryInk)
                                            .lineLimit(1)
                                        Text(song.artistText)
                                            .font(.system(size: 12))
                                            .foregroundColor(secondaryInk)
                                            .lineLimit(1)
                                    }
                                }
                                .onTapGesture { onSelectIndex(idx) }
                            }
                            .frame(width: side + 12, height: side * 1.38 + 56)
                        }
                    }
                    .padding(.horizontal, max(28, centerX - side / 2))
                    .padding(.vertical, 24)
                }
            }
        }
    }
}

private extension Double {
    func clamped(to range: ClosedRange<Double>) -> Double {
        min(max(self, range.lowerBound), range.upperBound)
    }
}
