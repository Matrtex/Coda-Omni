// Apple 全端 3D Cover Flow 封面流视图（特别向 iPod touch 横屏经典翻阅体验致敬）。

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
                Text("导入本地音乐后体验 3D Cover Flow")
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
                                RoundedRectangle(cornerRadius: 18, style: .continuous)
                                    .fill(
                                        LinearGradient(
                                            colors: [Color.pink.opacity(0.78), Color.indigo.opacity(0.82)],
                                            startPoint: .topLeading,
                                            endPoint: .bottomTrailing
                                        )
                                    )
                                    .overlay(
                                        Image(systemName: "music.note")
                                            .font(.system(size: 44, weight: .semibold))
                                            .foregroundColor(.white.opacity(0.88))
                                    )
                                    .frame(width: 170, height: 170)
                                    .rotation3DEffect(.degrees(angle), axis: (x: 0, y: 1, z: 0))
                                    .shadow(radius: 12)

                                Text(song.title)
                                    .font(.caption.weight(.semibold))
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                            }
                            .onTapGesture { onSelectIndex(idx) }
                        }
                        .frame(width: 176, height: 210)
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
