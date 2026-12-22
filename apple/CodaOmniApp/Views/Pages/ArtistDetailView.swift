// Apple 全端歌手主页详情视图：大圆形头像、简介、热门单曲与专辑货架联动下钻。

import SwiftUI

struct ArtistDetailView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let sourceId: String
    let artistId: String
    let artistName: String
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onBack: () -> Void
    let onOpenAlbum: (AlbumSummaryModel) -> Void

    @State private var detail: ArtistDetailModel?
    @State private var isLoading = true

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
                HStack(spacing: 12) {
                    Button(action: onBack) {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .frame(width: 36, height: 36)
                            .codaLiquidGlass(in: Circle(), interactive: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel("返回")

                    Text("歌手主页")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(spec.secondaryInk)

                    Spacer()
                }
                .padding(.top, isWide ? 14 : 12)

                if isLoading {
                    HStack(spacing: 10) {
                        ProgressView()
                        Text("正在加载歌手资料与作品…")
                            .font(.system(size: 13.5))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 52)
                } else if let d = detail {
                    artistHeader(d)

                    if !d.briefDesc.isEmpty {
                        Text(d.briefDesc)
                            .font(.system(size: 12.5))
                            .foregroundColor(spec.secondaryInk)
                            .lineLimit(3)
                    }

                    Rectangle()
                        .fill(spec.hairline)
                        .frame(height: 0.7)

                    if !d.hotSongs.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            SectionHeaderView(
                                title: "热门作品（\(d.hotSongs.count)）",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            )
                            TrackListView(
                                tracks: d.hotSongs,
                                accentColor: spec.accentColor,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                hairline: spec.hairline
                            )
                        }
                    }

                    if !d.albums.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(
                                title: "专辑唱片（\(d.albums.count)）",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            )
                            AppleMusicAlbumShelf(
                                albums: d.albums,
                                isWide: isWide,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                activeAlbumKey: nil,
                                isAudioPlaying: audio.isPlaying,
                                onOpenAlbum: onOpenAlbum,
                                onQuickPlayAlbum: onOpenAlbum
                            )
                        }
                    }
                } else {
                    VStack(spacing: 10) {
                        Image(systemName: "person.crop.circle.badge.exclamationmark")
                            .font(.system(size: 28))
                            .foregroundColor(spec.secondaryInk)
                        Text("暂未获取到「\(artistName)」的歌手详情")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 48)
                    .background(spec.cardBg, in: IosSquircleShape(radius: 16))
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.bottom, 146)
        }
        .task(id: "\(sourceId):\(artistId):\(artistName)") {
            isLoading = true
            detail = await audio.bridge.fetchArtistDetail(sourceId: sourceId, artistId: artistId, name: artistName)
            isLoading = false
        }
    }

    private func artistHeader(_ d: ArtistDetailModel) -> some View {
        let size: CGFloat = isWide ? 132 : 92
        return HStack(spacing: 16) {
            ArtworkThumbnailView(urlString: d.avatarUrl, cornerRadius: size / 2)
                .frame(width: size, height: size)
                .clipShape(Circle())
                .overlay(Circle().strokeBorder(spec.hairline, lineWidth: 1))
                .shadow(color: Color.black.opacity(spec.isDark ? 0.34 : 0.14), radius: 12, y: 6)

            VStack(alignment: .leading, spacing: 6) {
                Text(d.name)
                    .font(.system(size: isWide ? 26 : 21, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(2)

                Text("\(d.musicSize) 首单曲 · \(d.albumSize) 张专辑")
                    .font(.system(size: 12.5))
                    .foregroundColor(spec.secondaryInk)

                if !d.hotSongs.isEmpty {
                    Button(action: { audio.playTracks(d.hotSongs, startIndex: 0) }) {
                        HStack(spacing: 6) {
                            Image(systemName: "play.fill")
                                .font(.system(size: 12, weight: .bold))
                            Text("播放热门单曲")
                                .font(.system(size: 13, weight: .semibold))
                        }
                        .foregroundColor(spec.accentForegroundInk)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                        .background(spec.accentColor, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .padding(.top, 2)
                }
            }

            Spacer(minLength: 0)
        }
    }
}
