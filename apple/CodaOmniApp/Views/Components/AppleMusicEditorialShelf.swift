// Apple Music 风格编辑精选竖版大卡与 1:1 唱片书架共享 SwiftUI 视图组件。

import SwiftUI

struct AppleMusicEditorialShelf: View {
    let tracks: [SongModel]
    let isWide: Bool
    let secondaryInk: Color
    let onPlayIndex: (Int) -> Void

    private let eyebrows = ["每日精选", "编辑推荐", "私人漫游", "沉浸声景", "器乐精选", "新辑速递"]

    var body: some View {
        let cardW: CGFloat = isWide ? 204 : 176
        let cardH: CGFloat = isWide ? 252 : 220

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 18 : 14) {
                ForEach(Array(tracks.prefix(6).enumerated()), id: \.element.id) { idx, song in
                    Button(action: { onPlayIndex(idx) }) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(eyebrows[idx % eyebrows.count])
                                .font(.system(size: 11.5, weight: .medium))
                                .foregroundColor(secondaryInk)
                                .lineLimit(1)

                            ZStack(alignment: .bottom) {
                                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 14)
                                    .frame(width: cardW, height: cardH)

                                LinearGradient(
                                    colors: [Color.clear, Color.black.opacity(0.45), Color.black.opacity(0.86)],
                                    startPoint: .top,
                                    endPoint: .bottom
                                )
                                .frame(height: cardH * 0.56)

                                HStack(alignment: .bottom, spacing: 8) {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(song.title)
                                            .font(.system(size: 14.5, weight: .bold))
                                            .foregroundColor(.white)
                                            .lineLimit(2)
                                        Text(song.artistText)
                                            .font(.system(size: 11.5))
                                            .foregroundColor(.white.opacity(0.76))
                                            .lineLimit(1)
                                    }
                                    Spacer(minLength: 0)
                                    Image(systemName: "play.fill")
                                        .font(.system(size: 11, weight: .bold))
                                        .foregroundColor(.white)
                                        .offset(x: 1)
                                        .frame(width: 28, height: 28)
                                        .background(Color.white.opacity(0.24), in: Circle())
                                }
                                .padding(.horizontal, 12)
                                .padding(.bottom, 12)
                            }
                            .frame(width: cardW, height: cardH)
                            .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                            .overlay(
                                RoundedRectangle(cornerRadius: 14, style: .continuous)
                                    .strokeBorder(Color.white.opacity(0.12), lineWidth: 0.7)
                            )
                            .shadow(color: Color.black.opacity(0.24), radius: 14, y: 6)
                        }
                        .frame(width: cardW, alignment: .leading)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.vertical, 2)
        }
    }
}

struct AppleMusicSquareShelf: View {
    let tracks: [SongModel]
    let isWide: Bool
    let primaryInk: Color
    let secondaryInk: Color
    let onPlayIndex: (Int) -> Void

    var body: some View {
        let size: CGFloat = isWide ? 164 : 138

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 16 : 12) {
                ForEach(Array(tracks.prefix(6).enumerated()), id: \.element.id) { idx, song in
                    Button(action: { onPlayIndex(idx) }) {
                        VStack(alignment: .leading, spacing: 6) {
                            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 10)
                                .frame(width: size, height: size)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        .strokeBorder(Color.white.opacity(0.1), lineWidth: 0.7)
                                )
                                .shadow(color: Color.black.opacity(0.18), radius: 10, y: 4)

                            Text(song.title)
                                .font(.system(size: 13, weight: .medium))
                                .foregroundColor(primaryInk)
                                .lineLimit(1)

                            Text(song.artistText)
                                .font(.system(size: 11.5))
                                .foregroundColor(secondaryInk)
                                .lineLimit(1)
                        }
                        .frame(width: size, alignment: .leading)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.vertical, 2)
        }
    }
}
