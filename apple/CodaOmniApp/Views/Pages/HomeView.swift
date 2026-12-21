// Apple 全端主页视图：顶部操作栏、空态纯净引导、编辑精选横滑卡片与最近播放唱片墙。

import SwiftUI

struct HomeView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let tracks: [SongModel]
    let pagePadding: CGFloat
    let isWide: Bool
    let accentColor: Color
    let primaryInk: Color
    let secondaryInk: Color
    let cardBg: Color
    let hairline: Color
    let onImportLocal: () -> Void
    let onRefresh: () async -> Void

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 22) {
                VStack(alignment: .leading, spacing: 12) {
                    HStack(alignment: .center) {
                        Text("主页")
                            .font(.system(size: 32, weight: .bold))
                            .foregroundColor(primaryInk)
                        Spacer()
                        HStack(spacing: 8) {
                            Button(action: onImportLocal) {
                                Image(systemName: "folder.badge.plus")
                                    .font(.system(size: 15, weight: .medium))
                                    .foregroundColor(primaryInk)
                                    .frame(width: 36, height: 36)
                                    .codaLiquidGlass(in: Circle(), interactive: true)
                            }
                            .buttonStyle(LiquidGlassButtonStyle())

                            Button(action: { Task { await onRefresh() } }) {
                                Image(systemName: "arrow.clockwise")
                                    .font(.system(size: 14, weight: .medium))
                                    .foregroundColor(primaryInk)
                                    .frame(width: 36, height: 36)
                                    .codaLiquidGlass(in: Circle(), interactive: true)
                            }
                            .buttonStyle(LiquidGlassButtonStyle())
                        }
                    }

                    Rectangle()
                        .fill(hairline)
                        .frame(height: 0.7)
                }

                if tracks.isEmpty {
                    VStack(spacing: 10) {
                        Image(systemName: "music.note.house")
                            .font(.system(size: 28))
                            .foregroundColor(secondaryInk)
                        Text("开始你的纯净聆听")
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(primaryInk)
                        Text("零内置商业平台插件 · 导入本机音频或连接自托管 Bridge 即可聆听")
                            .font(.system(size: 12))
                            .foregroundColor(secondaryInk)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 36)
                    .padding(.horizontal, 18)
                    .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                } else {
                    VStack(alignment: .leading, spacing: 12) {
                        SectionHeaderView(title: "为你精选", primaryInk: primaryInk, secondaryInk: secondaryInk)
                        AppleMusicEditorialShelf(
                            tracks: tracks,
                            isWide: isWide,
                            secondaryInk: secondaryInk
                        ) { idx in
                            audio.playTracks(tracks, startIndex: idx)
                        }
                    }

                    VStack(alignment: .leading, spacing: 10) {
                        SectionHeaderView(title: "为你挑选", primaryInk: primaryInk, secondaryInk: secondaryInk)
                        TrackListView(
                            tracks: Array(tracks.prefix(6)),
                            accentColor: accentColor,
                            primaryInk: primaryInk,
                            secondaryInk: secondaryInk,
                            hairline: hairline
                        )
                    }

                    VStack(alignment: .leading, spacing: 12) {
                        SectionHeaderView(title: "最近播放", primaryInk: primaryInk, secondaryInk: secondaryInk)
                        AppleMusicSquareShelf(
                            tracks: tracks,
                            isWide: isWide,
                            primaryInk: primaryInk,
                            secondaryInk: secondaryInk
                        ) { idx in
                            audio.playTracks(tracks, startIndex: idx)
                        }
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 18)
            .padding(.bottom, 136)
        }
    }
}
