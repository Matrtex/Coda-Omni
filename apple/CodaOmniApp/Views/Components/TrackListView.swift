// Apple 全端共享曲目行列表与章节标题组件。

import SwiftUI

struct SectionHeaderView: View {
    let title: String
    let primaryInk: Color
    let secondaryInk: Color
    var onTap: (() -> Void)? = nil

    var body: some View {
        if let onTap {
            Button(action: onTap) {
                headerLabel
            }
            .buttonStyle(.plain)
        } else {
            headerLabel
        }
    }

    private var headerLabel: some View {
        HStack(spacing: 4) {
            Text(title)
                .font(.system(size: 19, weight: .bold))
                .foregroundColor(primaryInk)
            Image(systemName: "chevron.right")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(secondaryInk)
        }
    }
}

struct TrackListView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let tracks: [SongModel]
    let accentColor: Color
    let primaryInk: Color
    let secondaryInk: Color
    let hairline: Color
    var showSourceBadge: Bool = false
    var authPlatforms: [PlatformAccountSummary] = []
    var onOpenArtist: ((SongModel) -> Void)? = nil

    var body: some View {
        LazyVStack(spacing: 0) {
            ForEach(Array(tracks.enumerated()), id: \.element.songKey) { idx, song in
                let active = audio.currentSong?.songKey == song.songKey
                let isRowPlaying = active && audio.isPlaying
                VStack(spacing: 0) {
                    HStack(spacing: 12) {
                        Button(action: {
                            if active {
                                audio.togglePlayPause()
                            } else {
                                audio.playTracks(tracks, startIndex: idx)
                            }
                        }) {
                            HStack(spacing: 12) {
                                ZStack {
                                    ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 8)
                                        .frame(width: 46, height: 46)
                                        .clipShape(IosSquircleShape(radius: 8))
                                        .shadow(color: Color.black.opacity(0.16), radius: 5, y: 2)

                                    if isRowPlaying {
                                        IosSquircleShape(radius: 8)
                                            .fill(Color.black.opacity(0.45))
                                            .frame(width: 46, height: 46)
                                        ThreeBarEqualizerView(color: .white)
                                    }
                                }
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(song.title)
                                        .font(.system(size: 14.5, weight: active ? .bold : .medium))
                                        .foregroundColor(active ? accentColor : primaryInk)
                                        .lineLimit(1)
                                    Text(song.artistText)
                                        .font(.system(size: 12))
                                        .foregroundColor(secondaryInk)
                                        .lineLimit(1)
                                }
                                Spacer()
                                if showSourceBadge {
                                    let pf = authPlatforms.first { $0.sourceId == song.sourceId }
                                    let label = song.sourceId == "local" ? "本地" : (pf?.shortName.isEmpty == false ? pf!.shortName : (pf?.name.isEmpty == false ? pf!.name : song.sourceId))
                                    if !label.isEmpty {
                                        HStack(spacing: 4) {
                                            if song.sourceId != "local" {
                                                PlatformLogoView(
                                                    sourceId: song.sourceId,
                                                    name: label,
                                                    iconUrl: pf?.iconUrl,
                                                    brandColorHex: pf?.brandColor,
                                                    glyph: pf?.glyph,
                                                    size: 12,
                                                    radius: 3
                                                )
                                            }
                                            Text(label)
                                                .font(.system(size: 10, weight: .medium))
                                                .foregroundColor(secondaryInk)
                                                .lineLimit(1)
                                        }
                                        .padding(.horizontal, 6)
                                        .padding(.vertical, 2.5)
                                        .background(hairline.opacity(0.65), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                                    }
                                }
                                Text(MusicFormatters.formatDuration(ms: song.durationMs))
                                    .font(.system(size: 12).monospacedDigit())
                                    .foregroundColor(secondaryInk)
                            }
                        }
                        .buttonStyle(.plain)

                        Button(action: { audio.enqueueNext(song) }) {
                            Image(systemName: "text.badge.plus")
                                .font(.system(size: 13))
                                .foregroundColor(secondaryInk)
                                .padding(6)
                        }
                        .buttonStyle(.plain)
                        .help("下一首播放")
                    }
                    .padding(.vertical, 8)
                    .contextMenu {
                        Button("立即播放") { audio.playTracks(tracks, startIndex: idx) }
                        Button("下一首播放") { audio.enqueueNext(song) }
                        Button("加入播放列表") { audio.addToQueue(song) }
                        if let onOpenArtist {
                            Button("查看歌手：\(song.artistText)") { onOpenArtist(song) }
                        }
                        Button(audio.isFavorite(song) ? "取消喜欢" : "加入我喜欢") { audio.toggleFavorite(song) }
                    }

                    if idx + 1 < tracks.count {
                        Rectangle()
                            .fill(hairline)
                            .frame(height: 0.5)
                            .padding(.leading, 58)
                    }
                }
            }
        }
    }
}
