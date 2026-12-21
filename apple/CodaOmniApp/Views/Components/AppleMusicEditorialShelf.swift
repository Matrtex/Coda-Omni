// Apple Music 风格编辑精选竖版大卡、1:1 唱片书架与统一液态玻璃卡片播控球（含三柱律动声波动画）。

import SwiftUI

/// 三柱实时律动均衡声波视图（纯原生 TimelineView 驱动，随播放状态自动启停）。
struct ThreeBarEqualizerView: View {
    let color: Color

    var body: some View {
        TimelineView(.animation) { timeline in
            let t = timeline.date.timeIntervalSinceReferenceDate
            let h1 = CGFloat(0.30 + 0.70 * (0.5 + 0.5 * sin(t * 7.8)))
            let h2 = CGFloat(0.42 + 0.56 * (0.5 + 0.5 * sin(t * 9.6 + 1.8)))
            let h3 = CGFloat(0.26 + 0.68 * (0.5 + 0.5 * sin(t * 6.9 + 3.4)))

            HStack(alignment: .bottom, spacing: 2.2) {
                Capsule()
                    .fill(color)
                    .frame(width: 2.6, height: 13)
                    .scaleEffect(y: h1, anchor: .bottom)
                Capsule()
                    .fill(color)
                    .frame(width: 2.6, height: 13)
                    .scaleEffect(y: h2, anchor: .bottom)
                Capsule()
                    .fill(color)
                    .frame(width: 2.6, height: 13)
                    .scaleEffect(y: h3, anchor: .bottom)
            }
            .frame(height: 13)
        }
    }
}

private struct CardOrbPressButtonStyle: ButtonStyle {
    let isHovered: Bool

    func makeBody(configuration: Configuration) -> some View {
        let scale: CGFloat = configuration.isPressed ? 0.90 : (isHovered ? 1.14 : 1.0)
        configuration.label
            .scaleEffect(scale)
            .animation(.spring(response: 0.24, dampingFraction: 0.62), value: configuration.isPressed)
            .animation(.spring(response: 0.26, dampingFraction: 0.66), value: isHovered)
    }
}

/// 歌单/精选卡片右下角统一液态玻璃播控球：复用 codaLiquidGlass(in: Circle(), interactive: true)，支持按压弹簧微弹与正在播放三柱律动声波。
struct CardPlayOrbButton: View {
    @Environment(\.colorScheme) private var colorScheme
    let isPlaying: Bool
    var size: CGFloat = 34
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        let ink = CodaLiquidGlassSpec.resolved(for: colorScheme).primaryInk

        Button(action: action) {
            ZStack {
                if isPlaying {
                    ThreeBarEqualizerView(color: ink)
                } else {
                    Image(systemName: "play.fill")
                        .font(.system(size: 11.5, weight: .bold))
                        .foregroundColor(ink)
                        .offset(x: 1.2)
                }
            }
            .frame(width: size, height: size)
            .codaLiquidGlass(in: Circle(), interactive: true)
        }
        .buttonStyle(CardOrbPressButtonStyle(isHovered: isHovered))
        .onHover { hovering in
            isHovered = hovering
        }
        .accessibilityLabel(isPlaying ? "正在播放" : "立即播放")
    }
}

/// 横向滚动货架右侧 24pt 柔和渐隐遮罩：自然提示可继续向右横滑，同时避免视觉生硬截断。
struct TrailingSoftFadeMask: ViewModifier {
    var fadeWidth: CGFloat = 24

    func body(content: Content) -> some View {
        content.mask(
            GeometryReader { geo in
                let width = max(geo.size.width, 1)
                let stop = max(0.0, min(0.99, (width - fadeWidth) / width))
                LinearGradient(
                    stops: [
                        .init(color: .black, location: 0.0),
                        .init(color: .black, location: stop),
                        .init(color: .clear, location: 1.0),
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                )
            }
        )
    }
}

struct AppleMusicEditorialShelf: View {
    let tracks: [SongModel]
    let isWide: Bool
    let secondaryInk: Color
    var currentSongKey: String? = nil
    var isAudioPlaying: Bool = false
    let onPlayIndex: (Int) -> Void
    var onTogglePlayPause: (() -> Void)? = nil

    private let eyebrows = ["每日精选", "编辑推荐", "私人漫游", "沉浸声景", "器乐精选", "新辑速递"]

    var body: some View {
        let cardW: CGFloat = isWide ? 204 : 176
        let cardH: CGFloat = isWide ? 252 : 220

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 18 : 14) {
                ForEach(Array(tracks.prefix(16).enumerated()), id: \.element.songKey) { idx, song in
                    let isCurrentPlaying = isAudioPlaying && currentSongKey == song.songKey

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
                            .allowsHitTesting(false)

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
                                CardPlayOrbButton(isPlaying: isCurrentPlaying, size: 34) {
                                    if currentSongKey == song.songKey, let onTogglePlayPause {
                                        onTogglePlayPause()
                                    } else {
                                        onPlayIndex(idx)
                                    }
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.bottom, 12)
                        }
                        .frame(width: cardW, height: cardH)
                        .clipShape(IosSquircleShape(radius: 14))
                        .overlay(
                            IosSquircleShape(radius: 14)
                                .strokeBorder(Color.white.opacity(0.12), lineWidth: 0.7)
                        )
                        .shadow(color: Color.black.opacity(0.24), radius: 14, y: 6)
                        .contentShape(IosSquircleShape(radius: 14))
                        .onTapGesture {
                            onPlayIndex(idx)
                        }
                    }
                    .frame(width: cardW, alignment: .leading)
                }
            }
            .padding(.vertical, 2)
            .padding(.trailing, 24)
        }
        .modifier(TrailingSoftFadeMask())
    }
}

struct AppleMusicSquareShelf: View {
    let tracks: [SongModel]
    let isWide: Bool
    let primaryInk: Color
    let secondaryInk: Color
    var currentSongKey: String? = nil
    var isAudioPlaying: Bool = false
    let onPlayIndex: (Int) -> Void
    var onTogglePlayPause: (() -> Void)? = nil

    var body: some View {
        let size: CGFloat = isWide ? 164 : 138

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 16 : 12) {
                ForEach(Array(tracks.prefix(16).enumerated()), id: \.element.songKey) { idx, song in
                    let isCurrentPlaying = isAudioPlaying && currentSongKey == song.songKey

                    VStack(alignment: .leading, spacing: 6) {
                        ZStack(alignment: .bottomTrailing) {
                            ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 12)
                                .frame(width: size, height: size)
                                .clipShape(IosSquircleShape(radius: 12))
                                .overlay(
                                    IosSquircleShape(radius: 12)
                                        .strokeBorder(Color.white.opacity(0.10), lineWidth: 0.7)
                                )
                                .shadow(color: Color.black.opacity(0.18), radius: 10, y: 4)
                                .onTapGesture {
                                    onPlayIndex(idx)
                                }

                            CardPlayOrbButton(isPlaying: isCurrentPlaying, size: 32) {
                                if currentSongKey == song.songKey, let onTogglePlayPause {
                                    onTogglePlayPause()
                                } else {
                                    onPlayIndex(idx)
                                }
                            }
                            .padding(8)
                        }
                        .frame(width: size, height: size)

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
                    .contentShape(Rectangle())
                    .onTapGesture {
                        onPlayIndex(idx)
                    }
                }
            }
            .padding(.vertical, 2)
            .padding(.trailing, 24)
        }
        .modifier(TrailingSoftFadeMask())
    }
}

/// 推荐歌单横滑货架：支持专属每日推荐徽章、统一液态玻璃右下播控球与三柱律动声波。
struct AppleMusicPlaylistShelf: View {
    let playlists: [PlaylistSummaryModel]
    let isWide: Bool
    let primaryInk: Color
    let secondaryInk: Color
    var activePlaylistKey: String? = nil
    var isAudioPlaying: Bool = false
    let onOpenPlaylist: (PlaylistSummaryModel) -> Void
    let onQuickPlayPlaylist: (PlaylistSummaryModel) -> Void

    var body: some View {
        let size: CGFloat = isWide ? 168 : 142

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 16 : 12) {
                ForEach(playlists.prefix(16), id: \.playlistKey) { playlist in
                    let isCurrentPlaying = isAudioPlaying && activePlaylistKey == playlist.playlistKey

                    VStack(alignment: .leading, spacing: 6) {
                        ZStack(alignment: .bottomTrailing) {
                            ZStack(alignment: .topLeading) {
                                ArtworkThumbnailView(urlString: playlist.coverUrl, cornerRadius: 14)
                                    .frame(width: size, height: size)
                                    .clipShape(IosSquircleShape(radius: 14))
                                    .overlay(
                                        IosSquircleShape(radius: 14)
                                            .strokeBorder(Color.white.opacity(0.10), lineWidth: 0.7)
                                    )
                                    .shadow(color: Color.black.opacity(0.18), radius: 10, y: 4)

                                if playlist.isPersonalized {
                                    Text("每日专属")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundColor(.white)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 3)
                                        .background(Color.black.opacity(0.46), in: Capsule())
                                        .padding(8)
                                }
                            }
                            .onTapGesture { onOpenPlaylist(playlist) }

                            CardPlayOrbButton(isPlaying: isCurrentPlaying, size: 32) {
                                onQuickPlayPlaylist(playlist)
                            }
                            .padding(8)
                        }
                        .frame(width: size, height: size)

                        Text(playlist.name)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(primaryInk)
                            .lineLimit(2)

                        Text(playlist.subtitleText)
                            .font(.system(size: 11.2))
                            .foregroundColor(secondaryInk)
                            .lineLimit(1)
                    }
                    .frame(width: size, alignment: .leading)
                    .contentShape(Rectangle())
                    .onTapGesture { onOpenPlaylist(playlist) }
                }
            }
            .padding(.vertical, 2)
            .padding(.trailing, 24)
        }
        .modifier(TrailingSoftFadeMask())
    }
}

/// 热门唱片与新碟发现横滑货架：1:1 连续曲率唱片封面 + 统一液态玻璃播控球。
struct AppleMusicAlbumShelf: View {
    let albums: [AlbumSummaryModel]
    let isWide: Bool
    let primaryInk: Color
    let secondaryInk: Color
    var activeAlbumKey: String? = nil
    var isAudioPlaying: Bool = false
    let onOpenAlbum: (AlbumSummaryModel) -> Void
    let onQuickPlayAlbum: (AlbumSummaryModel) -> Void

    var body: some View {
        let size: CGFloat = isWide ? 168 : 142

        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: isWide ? 16 : 12) {
                ForEach(albums.prefix(16), id: \.albumKey) { album in
                    let isCurrentPlaying = isAudioPlaying && activeAlbumKey == album.albumKey

                    VStack(alignment: .leading, spacing: 6) {
                        ZStack(alignment: .bottomTrailing) {
                            ArtworkThumbnailView(urlString: album.coverUrl, cornerRadius: 14)
                                .frame(width: size, height: size)
                                .clipShape(IosSquircleShape(radius: 14))
                                .overlay(
                                    IosSquircleShape(radius: 14)
                                        .strokeBorder(Color.white.opacity(0.10), lineWidth: 0.7)
                                )
                                .shadow(color: Color.black.opacity(0.18), radius: 10, y: 4)
                                .onTapGesture { onOpenAlbum(album) }

                            CardPlayOrbButton(isPlaying: isCurrentPlaying, size: 32) {
                                onQuickPlayAlbum(album)
                            }
                            .padding(8)
                        }
                        .frame(width: size, height: size)

                        Text(album.name)
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(primaryInk)
                            .lineLimit(1)

                        Text(album.subtitleText)
                            .font(.system(size: 11.2))
                            .foregroundColor(secondaryInk)
                            .lineLimit(1)
                    }
                    .frame(width: size, alignment: .leading)
                    .contentShape(Rectangle())
                    .onTapGesture { onOpenAlbum(album) }
                }
            }
            .padding(.vertical, 2)
            .padding(.trailing, 24)
        }
        .modifier(TrailingSoftFadeMask())
    }
}
