// Apple 全端歌手主页详情视图：Apple Music 电影级肖像 Hero、三正圆钮（i/纯白正圆播放/星标）、最新发行、歌曲排行与专辑货架。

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
    @State private var infoExpanded = false
    @State private var isFollowed = false
    @State private var showAllSongs = false

    private var followKey: String {
        let name = detail?.name.isEmpty == false ? (detail?.name ?? artistName) : artistName
        let id = detail?.id.isEmpty == false ? (detail?.id ?? artistId) : artistId
        return "\(sourceId):\(id.isEmpty ? name : id)"
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                cinematicArtistHero
                    .padding(.top, isWide ? 14 : 10)

                if infoExpanded, let d = detail {
                    artistBioCard(d)
                        .transition(.opacity.combined(with: .move(edge: .top)))
                }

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
                    if let latest = d.albums.first {
                        latestReleaseSection(latest)
                    }

                    if !d.hotSongs.isEmpty {
                        let visibleSongs = (showAllSongs || d.hotSongs.count <= 8) ? d.hotSongs : Array(d.hotSongs.prefix(8))
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                Button(action: {
                                    guard d.hotSongs.count > 8 else { return }
                                    withAnimation(.spring(response: 0.30, dampingFraction: 0.82)) {
                                        showAllSongs.toggle()
                                    }
                                }) {
                                    HStack(spacing: 5) {
                                        Text("歌曲排行")
                                            .font(.system(size: 18, weight: .bold))
                                            .foregroundColor(spec.primaryInk)
                                        Image(systemName: "chevron.right")
                                            .font(.system(size: 12, weight: .bold))
                                            .foregroundColor(spec.secondaryInk)
                                    }
                                }
                                .buttonStyle(.plain)

                                Spacer()

                                if d.hotSongs.count > 8 {
                                    Button(action: {
                                        withAnimation(.spring(response: 0.30, dampingFraction: 0.82)) {
                                            showAllSongs.toggle()
                                        }
                                    }) {
                                        Text(showAllSongs ? "收起" : "全部 \(d.hotSongs.count) 首")
                                            .font(.system(size: 12, weight: .medium))
                                            .foregroundColor(spec.secondaryInk)
                                    }
                                    .buttonStyle(.plain)
                                }
                            }

                            TrackListView(
                                tracks: visibleSongs,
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
                                title: "专辑（\(d.albums.count)）",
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
            infoExpanded = false
            showAllSongs = false
            detail = await audio.bridge.fetchArtistDetail(sourceId: sourceId, artistId: artistId, name: artistName)
            isFollowed = Self.loadFollowedKeys().contains(followKey)
            isLoading = false
        }
    }

    private var cinematicArtistHero: some View {
        let heroHeight: CGFloat = isWide ? 390 : 326
        let displayName = detail?.name.isEmpty == false ? (detail?.name ?? artistName) : artistName
        let canPlay = !(detail?.hotSongs.isEmpty ?? true)
        let heroShape = IosSquircleShape(radius: 26)

        return ZStack {
            LinearGradient(
                colors: [
                    Color(red: 0.12, green: 0.13, blue: 0.19),
                    Color(red: 0.07, green: 0.08, blue: 0.12),
                    Color(red: 0.04, green: 0.04, blue: 0.06),
                ],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )

            if let avatarUrl = detail?.avatarUrl, !avatarUrl.isEmpty {
                // 同源氛围虚化延展底
                ArtworkThumbnailView(urlString: avatarUrl, cornerRadius: 0)
                    .scaledToFill()
                    .frame(maxWidth: .infinity, maxHeight: heroHeight)
                    .scaleEffect(1.16)
                    .blur(radius: 28)
                    .opacity(0.75)

                // 清晰肖像主体（宽屏完整居中不裁脸，手机端满幅顶对齐）
                ArtworkThumbnailView(urlString: avatarUrl, cornerRadius: 0)
                    .aspectRatio(contentMode: isWide ? .fit : .fill)
                    .frame(maxWidth: .infinity, maxHeight: heroHeight, alignment: .top)
            } else {
                Image(systemName: "person.fill")
                    .font(.system(size: 86, weight: .bold))
                    .foregroundColor(.white.opacity(0.12))
                    .offset(y: -22)
            }

            // 电影级底部融底遮罩
            LinearGradient(
                stops: [
                    .init(color: Color.black.opacity(0.18), location: 0.0),
                    .init(color: Color.clear, location: 0.36),
                    .init(color: Color(red: 0.04, green: 0.05, blue: 0.08).opacity(0.62), location: 0.68),
                    .init(color: Color(red: 0.035, green: 0.04, blue: 0.06).opacity(0.92), location: 1.0),
                ],
                startPoint: .top,
                endPoint: .bottom
            )

            // 左上角悬浮液态玻璃返回正圆钮
            VStack {
                HStack {
                    Button(action: onBack) {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(.white.opacity(0.94))
                            .frame(width: 36, height: 36)
                            .codaLiquidGlass(in: Circle(), interactive: true, isOverlay: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel("返回")
                    Spacer()
                }
                Spacer()
            }
            .padding(14)

            // 居中超大艺名 + 经典三正圆钮（左 i · 中 52pt 纯白正圆播放 · 右星标）
            VStack(spacing: 14) {
                Spacer()
                Text(displayName)
                    .font(.system(size: isWide ? 38 : 30, weight: .bold))
                    .foregroundColor(.white.opacity(0.98))
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    .shadow(color: .black.opacity(0.50), radius: 14, y: 3)

                HStack(spacing: 18) {
                    Button(action: {
                        withAnimation(.spring(response: 0.32, dampingFraction: 0.80)) {
                            infoExpanded.toggle()
                        }
                    }) {
                        Image(systemName: "info")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundColor(infoExpanded ? Color(red: 0.06, green: 0.07, blue: 0.10) : .white.opacity(0.95))
                            .frame(width: 38, height: 38)
                            .background(
                                infoExpanded ? Color.white.opacity(0.92) : Color.white.opacity(0.22),
                                in: Circle()
                            )
                            .overlay(Circle().strokeBorder(Color.white.opacity(0.30), lineWidth: 0.85))
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel("歌手简介")

                    // 100% 数学正圆纯白播放大钮（Circle）
                    Button(action: {
                        if let songs = detail?.hotSongs, !songs.isEmpty {
                            audio.playTracks(songs, startIndex: 0)
                        }
                    }) {
                        Image(systemName: "play.fill")
                            .font(.system(size: 21, weight: .bold))
                            .foregroundColor(Color(red: 0.06, green: 0.07, blue: 0.10))
                            .offset(x: 1.5)
                            .frame(width: 54, height: 54)
                            .background(Color.white.opacity(canPlay ? 0.98 : 0.56), in: Circle())
                            .shadow(color: .black.opacity(0.36), radius: 14, y: 4)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .disabled(!canPlay)
                    .accessibilityLabel("播放热门单曲")

                    Button(action: {
                        withAnimation(.spring(response: 0.28, dampingFraction: 0.72)) {
                            isFollowed = Self.toggleFollowed(key: followKey)
                        }
                    }) {
                        Image(systemName: isFollowed ? "star.fill" : "star")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(isFollowed ? Color(red: 1.0, green: 0.84, blue: 0.04) : .white.opacity(0.95))
                            .frame(width: 38, height: 38)
                            .background(
                                isFollowed ? Color(red: 1.0, green: 0.84, blue: 0.04).opacity(0.26) : Color.white.opacity(0.22),
                                in: Circle()
                            )
                            .overlay(
                                Circle().strokeBorder(
                                    isFollowed ? Color(red: 1.0, green: 0.84, blue: 0.04).opacity(0.60) : Color.white.opacity(0.30),
                                    lineWidth: 0.85
                                )
                            )
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel(isFollowed ? "取消关注" : "关注歌手")
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 20)
        }
        .frame(maxWidth: .infinity)
        .frame(height: heroHeight)
        .clipShape(heroShape)
    }

    private func artistBioCard(_ d: ArtistDetailModel) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("关于歌手")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                Spacer()
                Text("\(d.musicSize) 首单曲 · \(d.albumSize) 张专辑")
                    .font(.system(size: 11.5))
                    .foregroundColor(spec.secondaryInk)
            }
            Text(d.briefDesc.isEmpty ? "暂未收录该歌手的详细介绍。" : d.briefDesc)
                .font(.system(size: 12.5))
                .foregroundColor(spec.secondaryInk)
                .lineSpacing(3)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
        .codaLiquidGlass(in: IosSquircleShape(radius: 18), interactive: false)
    }

    private func latestReleaseSection(_ album: AlbumSummaryModel) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("最新发行")
                .font(.system(size: 18, weight: .bold))
                .foregroundColor(spec.primaryInk)

            Button(action: { onOpenAlbum(album) }) {
                HStack(spacing: 14) {
                    ArtworkThumbnailView(urlString: album.coverUrl, cornerRadius: 14)
                        .frame(width: 88, height: 88)
                        .clipShape(IosSquircleShape(radius: 14))

                    VStack(alignment: .leading, spacing: 4) {
                        if !album.publishDate.isEmpty {
                            Text(album.publishDate)
                                .font(.system(size: 11.5))
                                .foregroundColor(spec.secondaryInk)
                        }
                        Text(album.name)
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                        if album.trackCount > 0 {
                            Text("\(album.trackCount) 首歌曲")
                                .font(.system(size: 12))
                                .foregroundColor(spec.secondaryInk)
                        }
                    }

                    Spacer()

                    Image(systemName: "chevron.right")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(spec.secondaryInk)
                }
                .padding(12)
                .codaLiquidGlass(in: IosSquircleShape(radius: 18), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
    }

    private static let followedArtistsStorageKey = "coda_omni_followed_artists_v1"

    private static func loadFollowedKeys() -> Set<String> {
        let list = UserDefaults.standard.stringArray(forKey: followedArtistsStorageKey) ?? []
        return Set(list)
    }

    private static func toggleFollowed(key: String) -> Bool {
        var set = loadFollowedKeys()
        let nowFollowed: Bool
        if set.contains(key) {
            set.remove(key)
            nowFollowed = false
        } else {
            set.insert(key)
            nowFollowed = true
        }
        UserDefaults.standard.set(Array(set), forKey: followedArtistsStorageKey)
        return nowFollowed
    }
}
