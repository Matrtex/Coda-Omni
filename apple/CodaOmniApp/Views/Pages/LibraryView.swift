// Apple 全端音乐库个人资料中心：整合听歌统计、我的云端歌单、本地离线音频、我喜欢的音乐与最近播放。

import SwiftUI

struct LibraryView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let userPlaylists: [PlaylistSummaryModel]
    let localTracks: [SongModel]
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onOpenPlaylist: (PlaylistSummaryModel) -> Void
    let onImportLocal: () -> Void
    let onOpenDiscover: () -> Void

    @State private var selectedGroupId: String = "all"

    var body: some View {
        let report = audio.report
        let groups = PlaylistGroupSection.groupByPlatform(userPlaylists)
        let activeGroup = groups.first(where: { $0.id == selectedGroupId })
        let displayedPlaylists = activeGroup?.playlists ?? groups.flatMap { $0.playlists }

        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
                Text("音乐库")
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .padding(.trailing, isWide ? 44 : 52)

                HStack(spacing: 12) {
                    statBox(value: "\(report.totalPlays)", label: "累计播放")
                    statBox(value: "\(report.totalMinutes)", label: "收听分钟")
                    statBox(value: report.topArtist, label: "最常听歌手")
                }

                HStack(spacing: 10) {
                    quickActionButton(
                        title: localTracks.isEmpty ? "导入本地音频" : "本机音频 (\(localTracks.count))",
                        icon: .localMusic,
                        action: onImportLocal
                    )
                    quickActionButton(title: "去新发现逛逛", icon: .explore, action: onOpenDiscover)
                }

                if !userPlaylists.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        SectionHeaderView(
                            title: "我的歌单（\(userPlaylists.count)）",
                            primaryInk: spec.primaryInk,
                            secondaryInk: spec.secondaryInk
                        )
                        ApplePlaylistGroupFilterBar(
                            groups: groups,
                            totalCount: userPlaylists.count,
                            selectedGroupId: $selectedGroupId,
                            spec: spec
                        )
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 12) {
                                ForEach(displayedPlaylists, id: \.playlistKey) { playlist in
                                    Button(action: { onOpenPlaylist(playlist) }) {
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
                                    }
                                    .buttonStyle(LiquidGlassButtonStyle())
                                }
                            }
                            .padding(.trailing, 20)
                        }
                        .modifier(TrailingSoftFadeMask())
                    }
                }

                if !localTracks.isEmpty {
                    SectionHeaderView(
                        title: "本地离线音频（\(localTracks.count)）",
                        primaryInk: spec.primaryInk,
                        secondaryInk: spec.secondaryInk
                    )
                    TrackListView(
                        tracks: Array(localTracks.prefix(8)),
                        accentColor: spec.accentColor,
                        primaryInk: spec.primaryInk,
                        secondaryInk: spec.secondaryInk,
                        hairline: spec.hairline
                    )
                }

                SectionHeaderView(
                    title: "我喜欢的音乐（\(audio.favorites.count)）",
                    primaryInk: spec.primaryInk,
                    secondaryInk: spec.secondaryInk
                )
                if audio.favorites.isEmpty {
                    emptySectionCard(text: "点击正在播放页的红心按钮，或在平台页登录账号同步个人云端喜欢歌单")
                } else {
                    TrackListView(
                        tracks: audio.favorites,
                        accentColor: spec.accentColor,
                        primaryInk: spec.primaryInk,
                        secondaryInk: spec.secondaryInk,
                        hairline: spec.hairline
                    )
                }

                SectionHeaderView(
                    title: "最近播放（\(audio.history.count)）",
                    primaryInk: spec.primaryInk,
                    secondaryInk: spec.secondaryInk
                )
                if audio.history.isEmpty {
                    emptySectionCard(text: "完整收听歌曲后，播放历史与听歌统计将自动汇聚于此")
                } else {
                    TrackListView(
                        tracks: audio.history.map { $0.song },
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

    private func quickActionButton(title: String, icon: CodaIconKind, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                CodaIconView(kind: icon, color: spec.primaryInk, size: 17, isActive: true)
                Text(title)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 13)
            .padding(.vertical, 11)
            .background(spec.cardBg, in: IosSquircleShape(radius: 14))
        }
        .buttonStyle(LiquidGlassButtonStyle())
    }

    private func statBox(value: String, label: String) -> some View {
        VStack(spacing: 4) {
            Text(value)
                .font(.system(size: 20, weight: .bold))
                .foregroundColor(spec.accentColor)
                .lineLimit(1)
            Text(label)
                .font(.system(size: 11.5))
                .foregroundColor(spec.secondaryInk)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 14)
        .padding(.horizontal, 8)
        .codaLiquidGlass(in: IosSquircleShape(radius: 18), interactive: false)
    }

    private func emptySectionCard(text: String) -> some View {
        Text(text)
            .font(.system(size: 12.5))
            .foregroundColor(spec.secondaryInk)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .background(spec.cardBg, in: IosSquircleShape(radius: 14))
            .overlay(
                IosSquircleShape(radius: 14)
                    .strokeBorder(spec.hairline, lineWidth: 0.7)
            )
    }
}
