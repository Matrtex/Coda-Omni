// Apple 全端主页分区「查看全部」完整浏览页：我的歌单按平台与创建/收藏分组大屏展示，其他分区全量浏览。

import SwiftUI

enum HomeSectionCollectionKind: Equatable {
    case myPlaylists
    case recommendPlaylists
    case featuredTracks
    case pickTracks
    case albums
    case recentTracks
}

struct HomeSectionCollectionView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let kind: HomeSectionCollectionKind
    let title: String
    let playlists: [PlaylistSummaryModel]
    let albums: [AlbumSummaryModel]
    let tracks: [SongModel]
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let activePlaylistKey: String?
    let activeAlbumKey: String?
    let onBack: () -> Void
    let onOpenPlaylist: (PlaylistSummaryModel) -> Void
    let onQuickPlayPlaylist: (PlaylistSummaryModel) -> Void
    let onOpenAlbum: (AlbumSummaryModel) -> Void
    let onQuickPlayAlbum: (AlbumSummaryModel) -> Void

    @State private var selectedGroupId: String = "all"

    private var columns: [GridItem] {
        [GridItem(.adaptive(minimum: isWide ? 162 : 146, maximum: 210), spacing: isWide ? 16 : 12)]
    }

    private var isTracksMode: Bool {
        kind == .featuredTracks || kind == .pickTracks || kind == .recentTracks
    }

    private var groupedUserPlaylists: [PlaylistGroupSection] {
        kind == .myPlaylists ? PlaylistGroupSection.groupByPlatform(playlists) : []
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                HStack(spacing: 12) {
                    Button(action: onBack) {
                        Image(systemName: "chevron.left")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .frame(width: 36, height: 36)
                            .codaLiquidGlass(in: Circle(), interactive: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .accessibilityLabel("返回主页")

                    Text(title)
                        .font(.system(size: isWide ? 28 : 24, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                        .lineLimit(1)

                    Spacer(minLength: 0)

                    if isTracksMode && !tracks.isEmpty {
                        Button(action: { audio.playTracks(tracks, startIndex: 0) }) {
                            Label("播放全部", systemImage: "play.fill")
                                .font(.system(size: 12.5, weight: .semibold))
                                .padding(.horizontal, 14)
                                .padding(.vertical, 8)
                                .background(spec.accentColor, in: Capsule())
                                .foregroundColor(spec.accentForegroundInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                }
                .padding(.trailing, isWide ? 44 : 52)

                Rectangle()
                    .fill(spec.hairline)
                    .frame(height: 0.7)

                if kind == .myPlaylists && !groupedUserPlaylists.isEmpty {
                    ApplePlaylistGroupFilterBar(
                        groups: groupedUserPlaylists,
                        totalCount: playlists.count,
                        selectedGroupId: $selectedGroupId,
                        spec: spec
                    )

                    let visibleGroups = selectedGroupId == "all"
                        ? groupedUserPlaylists
                        : groupedUserPlaylists.filter { $0.id == selectedGroupId }

                    ForEach(visibleGroups) { group in
                        VStack(alignment: .leading, spacing: 12) {
                            ApplePlaylistGroupSectionHeader(section: group, spec: spec)
                            playlistGrid(group.playlists)
                        }
                    }
                } else if kind == .myPlaylists || kind == .recommendPlaylists {
                    playlistGrid(playlists)
                } else if kind == .albums {
                    LazyVGrid(columns: columns, spacing: 18) {
                        ForEach(albums, id: \.albumKey) { album in
                            let playing = audio.isPlaying && activeAlbumKey == album.albumKey
                            VStack(alignment: .leading, spacing: 7) {
                                ZStack(alignment: .bottomTrailing) {
                                    ArtworkThumbnailView(urlString: album.coverUrl, cornerRadius: 14)
                                        .aspectRatio(1, contentMode: .fit)
                                        .clipShape(IosSquircleShape(radius: 14))
                                    CardPlayOrbButton(isPlaying: playing, size: 32) {
                                        onQuickPlayAlbum(album)
                                    }
                                    .padding(8)
                                }
                                Text(album.name)
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundColor(spec.primaryInk)
                                    .lineLimit(1)
                                Text(album.subtitleText)
                                    .font(.system(size: 11.5))
                                    .foregroundColor(spec.secondaryInk)
                                    .lineLimit(1)
                            }
                            .contentShape(Rectangle())
                            .onTapGesture { onOpenAlbum(album) }
                        }
                    }
                } else {
                    TrackListView(
                        tracks: tracks,
                        accentColor: spec.accentColor,
                        primaryInk: spec.primaryInk,
                        secondaryInk: spec.secondaryInk,
                        hairline: spec.hairline
                    )
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 14)
            .padding(.bottom, 146)
        }
    }

    private func playlistGrid(_ items: [PlaylistSummaryModel]) -> some View {
        LazyVGrid(columns: columns, spacing: 18) {
            ForEach(items, id: \.playlistKey) { playlist in
                let playing = audio.isPlaying && activePlaylistKey == playlist.playlistKey
                VStack(alignment: .leading, spacing: 7) {
                    ZStack(alignment: .bottomTrailing) {
                        ArtworkThumbnailView(urlString: playlist.coverUrl, cornerRadius: 14)
                            .aspectRatio(1, contentMode: .fit)
                            .clipShape(IosSquircleShape(radius: 14))
                        CardPlayOrbButton(isPlaying: playing, size: 32) {
                            onQuickPlayPlaylist(playlist)
                        }
                        .padding(8)
                    }
                    Text(playlist.name)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(spec.primaryInk)
                        .lineLimit(2)
                    Text(playlist.subtitleText)
                        .font(.system(size: 11.5))
                        .foregroundColor(spec.secondaryInk)
                        .lineLimit(1)
                }
                .contentShape(Rectangle())
                .onTapGesture { onOpenPlaylist(playlist) }
            }
        }
    }
}
