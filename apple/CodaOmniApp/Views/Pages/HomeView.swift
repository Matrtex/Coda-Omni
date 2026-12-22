// Apple 全端主页视图：声源透镜轨道、我的歌单、为你专属推荐歌单、编辑精选、为你挑选、热门唱片与歌单/唱片/歌手下钻详情。

import SwiftUI

struct HomeView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let tracks: [SongModel]
    let recommendPlaylists: [PlaylistSummaryModel]
    let userPlaylists: [PlaylistSummaryModel]
    let recommendAlbums: [AlbumSummaryModel]
    let authPlatforms: [PlatformAccountSummary]
    let isLoadingRecommend: Bool
    @Binding var selectedSourceId: String
    @Binding var openedPlaylist: PlaylistSummaryModel?
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onSelectSource: (String) -> Void
    let onImportLocal: () -> Void
    let onOpenPlatforms: () -> Void
    let onRefresh: () async -> Void

    @State private var openedAlbum: AlbumSummaryModel? = nil
    @State private var openedArtistSong: SongModel? = nil
    @State private var openedCollection: HomeSectionCollectionKind? = nil
    @State private var detailTracks: [SongModel] = []
    @State private var isLoadingDetail = false
    @State private var activePlaylistKey: String? = nil
    @State private var activeAlbumKey: String? = nil
    @State private var selectedPlaylistGroupId: String = "all"

    private var headerTitle: String {
        HomePlatformLensItem.build(from: authPlatforms).first(where: { $0.id == selectedSourceId })?.fullName ?? "主页"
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
        let hasOverlay = openedPlaylist != nil || openedAlbum != nil || openedArtistSong != nil || openedCollection != nil
        // ZStack 叠加层导航：主页所有纵/横向货架完整保活，进入详情返回后保持原滑动位置不重刷
        ZStack {
            homeFeedScrollView
                .allowsHitTesting(!hasOverlay)

            if let colKind = openedCollection {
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
                .background(spec.pageBg.ignoresSafeArea())
            }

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
                    },
                    onOpenArtist: { openArtist(from: $0) }
                )
                .background(spec.pageBg.ignoresSafeArea())
                .task(id: playlist.playlistKey) {
                    await loadPlaylistDetail(playlist)
                }
            }

            if let album = openedAlbum {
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
                    },
                    onOpenArtist: { openArtist(from: $0) }
                )
                .background(spec.pageBg.ignoresSafeArea())
                .task(id: album.albumKey) {
                    await loadAlbumDetail(album)
                }
            }

            if let artistSong = openedArtistSong {
                ArtistDetailView(
                    sourceId: artistSong.sourceId,
                    artistId: artistSong.artistId,
                    artistName: artistSong.artistText.split(separator: "/").first.map { String($0).trimmingCharacters(in: .whitespaces) } ?? artistSong.artistText,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    onBack: {
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedArtistSong = nil
                        }
                    },
                    onOpenAlbum: { alb in
                        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                            openedArtistSong = nil
                            openedAlbum = alb
                        }
                    }
                )
                .background(spec.pageBg.ignoresSafeArea())
            }
        }
    }

    private func openArtist(from song: SongModel) {
        withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
            openedPlaylist = nil
            openedAlbum = nil
            openedArtistSong = song
        }
    }

    private var homeFeedScrollView: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 22) {
                HomeHeaderSectionView(
                    headerTitle: headerTitle,
                    selectedSourceId: selectedSourceId,
                    isWide: isWide,
                    spec: spec,
                    onSelectSource: onSelectSource,
                    onImportLocal: onImportLocal,
                    onRefresh: onRefresh
                )

                if !isWide {
                    HomeCompactPlatformRailView(
                        selectedSourceId: selectedSourceId,
                        authPlatforms: authPlatforms,
                        spec: spec,
                        onSelectSource: onSelectSource
                    )
                }

                if !hasAnyHomeContent {
                    HomeEmptyStateCard(
                        isLoading: isLoadingRecommend,
                        hasPlatforms: authPlatforms.contains(where: \.enabled),
                        spec: spec,
                        onOpenPlatforms: onOpenPlatforms,
                        onRefresh: onRefresh
                    )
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
                                hairline: spec.hairline,
                                onOpenArtist: { openArtist(from: $0) }
                            )
                            if tracks.count > 6 {
                                Button(action: {
                                    withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                                        openedCollection = .pickTracks
                                    }
                                }) {
                                    HStack(spacing: 4) {
                                        Text("查看全部 \(tracks.count) 首精选推荐")
                                            .font(.system(size: 13, weight: .semibold))
                                        Image(systemName: "chevron.right")
                                            .font(.system(size: 11.5, weight: .semibold))
                                    }
                                    .foregroundColor(spec.secondaryInk)
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 11)
                                    .background(spec.cardBg, in: IosSquircleShape(radius: 14))
                                    .overlay(IosSquircleShape(radius: 14).strokeBorder(spec.hairline, lineWidth: 0.7))
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                            }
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

    private var myPlaylistsSection: some View {
        let groups = PlaylistGroupSection.groupByPlatform(userPlaylists)
        let activeGroup = groups.first(where: { $0.id == selectedPlaylistGroupId })
        let displayed = activeGroup?.playlists ?? groups.flatMap { $0.playlists }

        return VStack(alignment: .leading, spacing: 11) {
            SectionHeaderView(
                title: "我的歌单（\(userPlaylists.count)）",
                primaryInk: spec.primaryInk,
                secondaryInk: spec.secondaryInk
            ) {
                withAnimation(.spring(response: 0.34, dampingFraction: 0.82)) {
                    openedCollection = .myPlaylists
                }
            }

            ApplePlaylistGroupFilterBar(
                groups: groups,
                totalCount: userPlaylists.count,
                selectedGroupId: $selectedPlaylistGroupId,
                spec: spec
            )

            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 12) {
                    ForEach(displayed, id: \.playlistKey) { playlist in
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
        if let cached = DetailPageMemoryCache.shared.playlist(for: playlist.playlistKey) {
            detailTracks = cached
            isLoadingDetail = false
            return
        }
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
        DetailPageMemoryCache.shared.storePlaylist(fetched, for: playlist.playlistKey)
        detailTracks = fetched.isEmpty ? tracks : fetched
    }

    private func loadAlbumDetail(_ album: AlbumSummaryModel) async {
        if let cached = DetailPageMemoryCache.shared.album(for: album.albumKey) {
            detailTracks = cached
            isLoadingDetail = false
            return
        }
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
        DetailPageMemoryCache.shared.storeAlbum(fetched, for: album.albumKey)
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
