// Apple 全端歌手主页详情视图：Apple Music / Windows 同款通顶通边电影级肖像大屏、统一液态玻璃三正圆钮、最新发行、歌曲排行与专辑货架。

import SwiftUI

/// 通知主外壳当前处于全幅通顶歌手详情大屏模式，自动隐藏顶部雾幕与标题栏杂项。
struct ImmersiveArtistHeroPreferenceKey: PreferenceKey {
    static var defaultValue: Bool = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) {
        value = value || nextValue()
    }
}

/// Apple 全端详情页会话级内存缓存（歌手/专辑/歌单二次进入零加载秒开，杜绝返回与重进重复拉取）。
@MainActor
final class DetailPageMemoryCache {
    static let shared = DetailPageMemoryCache()
    private var artists: [String: ArtistDetailModel] = [:]
    private var artistOrder: [String] = []
    private var albumTracks: [String: [SongModel]] = [:]
    private var albumOrder: [String] = []
    private var playlistTracks: [String: [SongModel]] = [:]
    private var playlistOrder: [String] = []

    func artist(for key: String) -> ArtistDetailModel? { artists[key] }
    func storeArtist(_ value: ArtistDetailModel, for key: String) {
        artists[key] = value
        artistOrder.removeAll { $0 == key }
        artistOrder.append(key)
        if artistOrder.count > 40, let oldest = artistOrder.first {
            artistOrder.removeFirst()
            artists.removeValue(forKey: oldest)
        }
    }

    func album(for key: String) -> [SongModel]? { albumTracks[key] }
    func storeAlbum(_ tracks: [SongModel], for key: String) {
        guard !tracks.isEmpty else { return }
        albumTracks[key] = tracks
        albumOrder.removeAll { $0 == key }
        albumOrder.append(key)
        if albumOrder.count > 40, let oldest = albumOrder.first {
            albumOrder.removeFirst()
            albumTracks.removeValue(forKey: oldest)
        }
    }

    func playlist(for key: String) -> [SongModel]? { playlistTracks[key] }
    func storePlaylist(_ tracks: [SongModel], for key: String) {
        guard !tracks.isEmpty else { return }
        playlistTracks[key] = tracks
        playlistOrder.removeAll { $0 == key }
        playlistOrder.append(key)
        if playlistOrder.count > 40, let oldest = playlistOrder.first {
            playlistOrder.removeFirst()
            playlistTracks.removeValue(forKey: oldest)
        }
    }
}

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
                // 全幅通顶通边电影级歌手肖像大屏（无卡片外框与圆角裁切）
                cinematicArtistHero

                VStack(alignment: .leading, spacing: 18) {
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
        }
        .ignoresSafeArea(edges: .top)
        .preference(key: ImmersiveArtistHeroPreferenceKey.self, value: true)
        .task(id: "\(sourceId):\(artistId):\(artistName)") {
            let cacheKey = "\(sourceId.lowercased()):\(artistId.isEmpty ? artistName.lowercased() : artistId)"
            infoExpanded = false
            showAllSongs = false
            if let cached = DetailPageMemoryCache.shared.artist(for: cacheKey) {
                detail = cached
                isFollowed = Self.loadFollowedKeys().contains(followKey)
                isLoading = false
                return
            }
            isLoading = true
            let loaded = await audio.bridge.fetchArtistDetail(sourceId: sourceId, artistId: artistId, name: artistName)
            if let loaded {
                DetailPageMemoryCache.shared.storeArtist(loaded, for: cacheKey)
            }
            detail = loaded
            isFollowed = Self.loadFollowedKeys().contains(followKey)
            isLoading = false
        }
    }

    private var cinematicArtistHero: some View {
        let heroHeight: CGFloat = isWide ? 420 : 416
        let displayName = detail?.name.isEmpty == false ? (detail?.name ?? artistName) : artistName
        let canPlay = !(detail?.hotSongs.isEmpty ?? true)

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

                // 清晰肖像主体（宽屏完整居中不裁脸，手机端通顶通边满幅顶对齐）
                ArtworkThumbnailView(urlString: avatarUrl, cornerRadius: 0)
                    .aspectRatio(contentMode: isWide ? .fit : .fill)
                    .frame(maxWidth: .infinity, maxHeight: heroHeight, alignment: .top)
            } else {
                Image(systemName: "person.fill")
                    .font(.system(size: 92, weight: .bold))
                    .foregroundColor(.white.opacity(0.12))
                    .offset(y: -22)
            }

            // 1:1 对齐 Windows ArtistHeroBottomFadeBrush：底缘无缝消融进深/浅页面画布（末段 0.96~1.00 全实杜绝纹理细缝）
            LinearGradient(
                stops: spec.isDark ? [
                    .init(color: spec.pageBg.opacity(0.16), location: 0.0),
                    .init(color: Color.clear, location: 0.24),
                    .init(color: Color.clear, location: 0.56),
                    .init(color: spec.pageBg.opacity(0.38), location: 0.72),
                    .init(color: spec.pageBg.opacity(0.86), location: 0.88),
                    .init(color: spec.pageBg, location: 0.96),
                    .init(color: spec.pageBg, location: 1.0),
                ] : [
                    .init(color: Color.black.opacity(0.16), location: 0.0),
                    .init(color: Color.clear, location: 0.24),
                    .init(color: Color.clear, location: 0.56),
                    .init(color: Color(red: 0.03, green: 0.04, blue: 0.06).opacity(0.30), location: 0.72),
                    .init(color: spec.pageBg.opacity(0.86), location: 0.88),
                    .init(color: spec.pageBg, location: 0.96),
                    .init(color: spec.pageBg, location: 1.0),
                ],
                startPoint: .top,
                endPoint: .bottom
            )

            // 左上角悬浮液态玻璃返回正圆钮（避开顶部状态栏安全区）
            VStack {
                HStack {
                    Button(action: onBack) {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(.white.opacity(0.94))
                            .frame(width: 38, height: 38)
                            .codaLiquidGlass(in: Circle(), interactive: true, isOverlay: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel("返回")
                    Spacer()
                }
                Spacer()
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 20 : 56)

            // 居中超大艺名 + 经典三正圆钮（左统一液态玻璃 i · 中 54pt 纯白正圆播放 · 右统一液态玻璃星标）
            VStack(spacing: 14) {
                Spacer()
                Text(displayName)
                    .font(.system(size: isWide ? 40 : 34, weight: .bold))
                    .foregroundColor(.white.opacity(0.98))
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    .shadow(color: .black.opacity(0.52), radius: 16, y: 3)

                HStack(spacing: 18) {
                    Button(action: {
                        withAnimation(.spring(response: 0.32, dampingFraction: 0.80)) {
                            infoExpanded.toggle()
                        }
                    }) {
                        if infoExpanded {
                            Image(systemName: "info")
                                .font(.system(size: 15, weight: .bold))
                                .foregroundColor(Color(red: 0.06, green: 0.07, blue: 0.10))
                                .frame(width: 38, height: 38)
                                .background(Color.white.opacity(0.94), in: Circle())
                        } else {
                            Image(systemName: "info")
                                .font(.system(size: 15, weight: .bold))
                                .foregroundColor(.white.opacity(0.95))
                                .frame(width: 38, height: 38)
                                .codaLiquidGlass(in: Circle(), interactive: true, isOverlay: true)
                        }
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
                            .codaLiquidGlass(in: Circle(), interactive: true, isOverlay: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel(isFollowed ? "取消关注" : "关注歌手")
                }
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 22)
        }
        .frame(maxWidth: .infinity)
        .frame(height: heroHeight)
        .clipped()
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
