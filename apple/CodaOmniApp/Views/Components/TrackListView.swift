// Apple 全端共享曲目行列表与章节标题组件。

import SwiftUI

struct SectionHeaderView: View {
    let title: String
    let primaryInk: Color
    let secondaryInk: Color

    var body: some View {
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

    var body: some View {
        LazyVStack(spacing: 0) {
            ForEach(Array(tracks.enumerated()), id: \.element.id) { idx, song in
                let active = audio.currentSong?.songKey == song.songKey
                VStack(spacing: 0) {
                    HStack(spacing: 12) {
                        Button(action: { audio.playTracks(tracks, startIndex: idx) }) {
                            HStack(spacing: 12) {
                                ArtworkThumbnailView(urlString: song.coverUrl, cornerRadius: 8)
                                    .frame(width: 46, height: 46)
                                    .shadow(color: Color.black.opacity(0.16), radius: 5, y: 2)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(song.title)
                                        .font(.system(size: 14.5, weight: active ? .semibold : .medium))
                                        .foregroundColor(active ? accentColor : primaryInk)
                                        .lineLimit(1)
                                    Text(song.artistText)
                                        .font(.system(size: 12))
                                        .foregroundColor(secondaryInk)
                                        .lineLimit(1)
                                }
                                Spacer()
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
                    }
                    .padding(.vertical, 8)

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
