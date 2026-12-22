// Apple 全端主页视图：紧凑屏羽化声源轨道、我的歌单、为你专属推荐歌单、编辑精选、为你挑选、热门唱片与内嵌歌单详情。

import SwiftUI

struct HomeView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let tracks: [SongModel]
    let recommendPlaylists: [PlaylistSummaryModel]
    let userPlaylists: [PlaylistSummaryModel]
    let recommendAlbums: [AlbumSummaryModel]
    let authPlatforms: [PlatformAccountSummary]
    @Binding var selectedSourceId: String
    @Binding var openedPlaylist: PlaylistSummaryModel?
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onSelectSource: (String) -> Void
    let onImportLocal: () -> Void
    let onRefresh: () async -> Void

    @State private var openedAlbum: AlbumSummaryModel? = nil
    @State private var openedCollection: HomeSectionCollectionKind? = nil
    @State private var detailTracks: [SongModel] = []
    @State private var isLoadingDetail = false
    @State private var activePlaylistKey: String? = nil
    @State private var activeAlbumKey: String? = nil

    private let platformLensItems: [(id: String, shortName: String, fullName: String)] = [
        ("aggregate", "全部", "主页"),
        ("netease", "网易云", "网易云音乐"),
        ("qqmusic", "QQ", "QQ 音乐"),
        ("kugou", "酷狗", "酷狗音乐"),
        ("kuwo", "酷我", "酷我音乐"),
        ("qishui", "汽水", "汽水音乐"),
        ("itunes", "Apple", "Apple Music"),
        ("bilibili", "B站", "哔哩哔哩音乐"),
    ]

    private var headerTitle: String {
        platformLensItems.first(where: { $0.id == selectedSourceId })?.fullName ?? "主页"
    }

    private var hasPersonalizedRecommendation: Bool {
        recommendPlaylists.contains { $0.isPersonalized }
            || authPlatforms.contains { $0.loggedIn && (selectedSourceId == "aggregate" || $0.sourceId == selectedSourceId) }
    }

    private var recommendPlaylistsHeading: String {
        hasPersonalizedRecommendation ? "为你专属推荐歌单" : "推荐歌单"
    }

    private var hasAnyHomeContent: Bool {
        !tracks.isEmpty || !recommendPlaylists.isEmpty || !userPlaylists.isEmpty || !recommendAlbums.isEmpty
    }

    var body: some View {
        Group {
            if let playlist = openedPlaylist {
                HomePlaylistDetailView(
                    title: playlist.name,
                    subtitle: playlist.subtitleText,
                    coverUrl: playlist.coverUrl,
                    badgeText: playlist.isPersonalized ? "每日专属歌单" : playlist.sourceName,
                    tracks: detailTracks,
                    isLoading: isLoadingDetail,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    onBack: {
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedPlaylist = nil
                            detailTracks = []
                        }
                    }
                )
                .task(id: playlist.playlistKey) {
                    await loadPlaylistDetail(playlist)
                }
            } else if let album = openedAlbum {
                HomePlaylistDetailView(
                    title: album.name,
                    subtitle: album.subtitleText,
                    coverUrl: album.coverUrl,
                    badgeText: "新碟唱片",
                    tracks: detailTracks,
                    isLoading: isLoadingDetail,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    onBack: {
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedAlbum = nil
                            detailTracks = []
                        }
                    }
                )
                .task(id: album.albumKey) {
                    await loadAlbumDetail(album)
                }
            } else if let colKind = openedCollection {
                HomeSectionCollectionView(
                    kind: colKind,
                    title: collectionTitle(for: colKind),
                    playlists: colKind == .myPlaylists ? userPlaylists : recommendPlaylists,
                    albums: recommendAlbums,
                    tracks: tracks,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    activePlaylistKey: activePlaylistKey,
                    activeAlbumKey: activeAlbumKey,
                    onBack: {
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedCollection = nil
                        }
                    },
                    onOpenPlaylist: { pl in
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedAlbum = nil
                            openedPlaylist = pl
                        }
                    },
                    onQuickPlayPlaylist: { pl in Task { await quickPlayPlaylist(pl) } },
                    onOpenAlbum: { alb in
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedPlaylist = nil
                            openedAlbum = alb
                        }
                    },
                    onQuickPlayAlbum: { alb in Task { await quickPlayAlbum(alb) } }
                )
            } else {
                homeFeedScrollView
            }
        }
    }

    private var homeFeedScrollView: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 22) {
                headerSection

                if !isWide {
                    compactPlatformRail
                }

                if !hasAnyHomeContent {
                    emptyHomeCard
                } else {
                    if !userPlaylists.isEmpty {
                        myPlaylistsSection
                    }

                    if !recommendPlaylists.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(
                                title: recommendPlaylistsHeading,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            ) {
                                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                    openedCollection = .recommendPlaylists
                                }
                            }
                            AppleMusicPlaylistShelf(
                                playlists: recommendPlaylists,
                                isWide: isWide,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                activePlaylistKey: activePlaylistKey,
                                isAudioPlaying: audio.isPlaying,
                                onOpenPlaylist: { pl in
                                    withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                        openedAlbum = nil
                                        openedPlaylist = pl
                                    }
                                },
                                onQuickPlayPlaylist: { pl in
                                    Task { await quickPlayPlaylist(pl) }
                                }
                            )
                        }
                    }

                    if !tracks.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(
                                title: "为你精选",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            ) {
                                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                    openedCollection = .featuredTracks
                                }
                            }
                            AppleMusicEditorialShelf(
                                tracks: tracks,
                                isWide: isWide,
                                secondaryInk: spec.secondaryInk,
                                currentSongKey: audio.currentSong?.songKey,
                                isAudioPlaying: audio.isPlaying,
                                onPlayIndex: { idx in
                                    activePlaylistKey = nil
                                    activeAlbumKey = nil
                                    audio.playTracks(tracks, startIndex: idx)
                                },
                                onTogglePlayPause: { audio.togglePlayPause() }
                            )
                        }

                        VStack(alignment: .leading, spacing: 10) {
                            SectionHeaderView(
                                title: "为你挑选",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            ) {
                                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                    openedCollection = .pickTracks
                                }
                            }
                            TrackListView(
                                tracks: Array(tracks.prefix(6)),
                                accentColor: spec.accentColor,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                hairline: spec.hairline
                            )
                        }
                    }

                    if !recommendAlbums.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(
                                title: "热门唱片与发现",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            ) {
                                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                    openedCollection = .albums
                                }
                            }
                            AppleMusicAlbumShelf(
                                albums: recommendAlbums,
                                isWide: isWide,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                activeAlbumKey: activeAlbumKey,
                                isAudioPlaying: audio.isPlaying,
                                onOpenAlbum: { alb in
                                    withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                        openedPlaylist = nil
                                        openedAlbum = alb
                                    }
                                },
                                onQuickPlayAlbum: { alb in
                                    Task { await quickPlayAlbum(alb) }
                                }
                            )
                        }
                    } else if !tracks.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(
                                title: "热门唱片与发现",
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk
                            ) {
                                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                    openedCollection = .recentTracks
                                }
                            }
                            AppleMusicSquareShelf(
                                tracks: tracks,
                                isWide: isWide,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                currentSongKey: audio.currentSong?.songKey,
                                isAudioPlaying: audio.isPlaying,
                                onPlayIndex: { idx in
                                    activePlaylistKey = nil
                                    activeAlbumKey = nil
                                    audio.playTracks(tracks, startIndex: idx)
                                },
                                onTogglePlayPause: { audio.togglePlayPause() }
                            )
                        }
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 14)
            .padding(.bottom, 146)
        }
    }

    private var headerSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 10) {
                Text(headerTitle)
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(1)

                if selectedSourceId != "aggregate" {
                    Button(action: { onSelectSource("aggregate") }) {
                        Text("返回全部")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                            .background(spec.chipBg, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                Spacer(minLength: 0)

                if isWide {
                    headerActionButtons
                        .padding(.trailing, 44)
                }
            }
            .padding(.trailing, isWide ? 0 : 122)

            if !isWide {
                HStack(spacing: 8) {
                    Text(selectedSourceId == "aggregate" ? "多平台无损聚合推荐" : "当前声源精选")
                        .font(.system(size: 12))
                        .foregroundColor(spec.secondaryInk)
                    Spacer()
                    headerActionButtons
                }
            }

            Rectangle()
                .fill(spec.hairline)
                .frame(height: 0.7)
        }
    }

    private var headerActionButtons: some View {
        HStack(spacing: 8) {
            Button(action: onImportLocal) {
                Image(systemName: "folder.badge.plus")
                    .font(.system(size: 14.5, weight: .medium))
                    .foregroundColor(spec.primaryInk)
                    .frame(width: 34, height: 34)
                    .codaLiquidGlass(in: Circle(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .help("导入本地无损音频")

            Button(action: { Task { await onRefresh() } }) {
                Image(systemName: "arrow.clockwise")
                    .font(.system(size: 13.5, weight: .medium))
                    .foregroundColor(spec.primaryInk)
                    .frame(width: 34, height: 34)
                    .codaLiquidGlass(in: Circle(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .help("刷新推荐")
        }
    }

    /// 紧凑屏（iPhone / iPod touch）顶部横向羽化声源透镜轨道，与 Windows / Android 1:1 对齐。
    private var compactPlatformRail: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 7) {
                    ForEach(platformLensItems, id: \.id) { item in
                        let active = selectedSourceId == item.id
                        Button(action: {
                            withAnimation(.spring(response: 0.36, dampingFraction: 0.78)) {
                                onSelectSource(item.id)
                                proxy.scrollTo(item.id, anchor: .center)
                            }
                        }) {
                            HStack(spacing: 6) {
                                if item.id == "aggregate" {
                                    CodaIconView(
                                        kind: .allPlatforms,
                                        color: active ? spec.primaryInk : spec.secondaryInk,
                                        size: 14,
                                        isActive: active
                                    )
                                } else {
                                    PlatformLogoView(sourceId: item.id, name: item.shortName, size: 19, radius: 5.5)
                                }
                                Text(item.shortName)
                                    .font(.system(size: 12, weight: active ? .semibold : .medium))
                                    .foregroundColor(active ? spec.primaryInk : spec.secondaryInk)
                            }
                            .padding(.horizontal, 11)
                            .frame(height: 32)
                            .background {
                                if active {
                                    IosSquircleShape(radius: 12)
                                        .fill(spec.chipBg)
                                        .overlay(
                                            IosSquircleShape(radius: 12)
                                                .strokeBorder(spec.edgeTop.opacity(0.42), lineWidth: spec.edgeLineWidth)
                                        )
                                } else {
                                    IosSquircleShape(radius: 12)
                                        .fill(spec.cardBg)
                                }
                            }
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                        .id(item.id)
                    }
                }
                .padding(.horizontal, 12)
            }
        }
        .frame(height: 36)
        .mask(
            LinearGradient(
                stops: [
                    .init(color: .clear, location: 0.0),
                    .init(color: .black, location: 0.06),
                    .init(color: .black, location: 0.92),
                    .init(color: .clear, location: 1.0),
                ],
                startPoint: .leading,
                endPoint: .trailing
            )
        )
        .padding(.horizontal, -8)
    }

    private var myPlaylistsSection: some View {
        VStack(alignment: .leading, spacing: 11) {
            SectionHeaderView(
                title: "我的歌单（\(userPlaylists.count)）",
                primaryInk: spec.primaryInk,
                secondaryInk: spec.secondaryInk
            ) {
                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                    openedCollection = .myPlaylists
                }
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 12) {
                    ForEach(userPlaylists, id: \.playlistKey) { playlist in
                        Button(action: {
                            withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                openedAlbum = nil
                                openedPlaylist = playlist
                            }
                        }) {
                            HStack(spacing: 10) {
                                ArtworkThumbnailView(urlString: playlist.coverUrl, cornerRadius: 9)
                                    .frame(width: 46, height: 46)
                                    .clipShape(IosSquircleShape(radius: 9))
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(playlist.name)
                                        .font(.system(size: 13, weight: .semibold))
                                        .foregroundColor(spec.primaryInk)
                                        .lineLimit(1)
                                    Text(playlist.subtitleText)
                                        .font(.system(size: 11))
                                        .foregroundColor(spec.secondaryInk)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 0)
                            }
                            .padding(10)
                            .frame(width: isWide ? 226 : 204)
                            .background(spec.cardBg, in: IosSquircleShape(radius: 14))
                            .overlay(
                                IosSquircleShape(radius: 14)
                                    .strokeBorder(spec.hairline, lineWidth: 0.7)
                            )
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                }
                .padding(.trailing, 24)
            }
            .modifier(TrailingSoftFadeMask())
        }
    }

    private var emptyHomeCard: some View {
        VStack(spacing: 10) {
            Image(systemName: "music.note.house")
                .font(.system(size: 28))
                .foregroundColor(spec.secondaryInk)
            Text("开始你的纯净聆听")
                .font(.system(size: 15, weight: .semibold))
                .foregroundColor(spec.primaryInk)
            Text("内置合规多平台发现与本地离线无损播放 · 导入本机音频或刷新连接 Bridge 即可聆听")
                .font(.system(size: 12))
                .foregroundColor(spec.secondaryInk)
                .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 36)
        .padding(.horizontal, 18)
        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
        .overlay(
            IosSquircleShape(radius: 16)
                .strokeBorder(spec.hairline, lineWidth: 0.7)
        )
    }

    private func collectionTitle(for kind: HomeSectionCollectionKind) -> String {
        switch kind {
        case .myPlaylists: return "我的歌单"
        case .recommendPlaylists: return recommendPlaylistsHeading
        case .featuredTracks: return "为你精选"
        case .pickTracks: return "为你挑选"
        case .albums, .recentTracks: return "热门唱片与发现"
        }
    }

    private func loadPlaylistDetail(_ playlist: PlaylistSummaryModel) async {
        isLoadingDetail = true
        defer { isLoadingDetail = false }
        if ShowcaseLaunchOptions.isDemoShowcase {
            detailTracks = ShowcaseSeed.demoSongs()
            return
        }
        let fetched = await audio.bridge.fetchPlaylistDetail(
            sourceId: playlist.sourceId,
            playlistId: playlist.id,
            name: playlist.name
        )
        detailTracks = fetched.isEmpty ? tracks : fetched
    }

    private func loadAlbumDetail(_ album: AlbumSummaryModel) async {
        isLoadingDetail = true
        defer { isLoadingDetail = false }
        if ShowcaseLaunchOptions.isDemoShowcase {
            detailTracks = ShowcaseSeed.demoSongs()
            return
        }
        let fetched = await audio.bridge.fetchAlbumDetail(
            sourceId: album.sourceId,
            albumId: album.id,
            name: album.name,
            artist: album.artistName
        )
        detailTracks = fetched.isEmpty ? tracks : fetched
    }

    private func quickPlayPlaylist(_ playlist: PlaylistSummaryModel) async {
        if activePlaylistKey == playlist.playlistKey && audio.currentSong != nil {
            audio.togglePlayPause()
            return
        }
        activePlaylistKey = playlist.playlistKey
        activeAlbumKey = nil
        let fetched = ShowcaseLaunchOptions.isDemoShowcase
            ? ShowcaseSeed.demoSongs()
            : await audio.bridge.fetchPlaylistDetail(
                sourceId: playlist.sourceId,
                playlistId: playlist.id,
                name: playlist.name
            )
        let list = fetched.isEmpty ? tracks : fetched
        if !list.isEmpty {
            audio.playTracks(list, startIndex: 0)
        } else {
            audio.showToast("暂未获取到「\(playlist.name)」的可播曲目")
        }
    }

    private func quickPlayAlbum(_ album: AlbumSummaryModel) async {
        if activeAlbumKey == album.albumKey && audio.currentSong != nil {
            audio.togglePlayPause()
            return
        }
        activeAlbumKey = album.albumKey
        activePlaylistKey = nil
        let fetched = ShowcaseLaunchOptions.isDemoShowcase
            ? ShowcaseSeed.demoSongs()
            : await audio.bridge.fetchAlbumDetail(
                sourceId: album.sourceId,
                albumId: album.id,
                name: album.name,
                artist: album.artistName
            )
        let list = fetched.isEmpty ? tracks : fetched
        if !list.isEmpty {
            audio.playTracks(list, startIndex: 0)
        } else {
            audio.showToast("暂未获取到「\(album.name)」的可播曲目")
        }
    }
}
