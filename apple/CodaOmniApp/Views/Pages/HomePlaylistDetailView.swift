// Apple 全端主页内嵌歌单与唱片详情视图：左上圆形返回按钮、大封面头卡、一键播放全部与曲目清单。

import SwiftUI

struct HomePlaylistDetailView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let title: String
    let subtitle: String
    let coverUrl: String?
    let badgeText: String
    let tracks: [SongModel]
    let isLoading: Bool
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onBack: () -> Void
    var onOpenArtist: ((SongModel) -> Void)? = nil

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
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

                    Text(badgeText)
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(spec.secondaryInk)

                    Spacer()
                }
                .padding(.top, isWide ? 14 : 12)

                heroHeaderCard

                Rectangle()
                    .fill(spec.hairline)
                    .frame(height: 0.7)

                if isLoading {
                    HStack(spacing: 10) {
                        ProgressView()
                        Text("正在加载曲目列表…")
                            .font(.system(size: 13.5))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 48)
                } else if tracks.isEmpty {
                    VStack(spacing: 10) {
                        Image(systemName: "music.note")
                            .font(.system(size: 26))
                            .foregroundColor(spec.secondaryInk)
                        Text("暂无可播放曲目")
                            .font(.system(size: 14.5, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                        Text("暂未加载到曲目，可稍后下拉或点击刷新重试")
                            .font(.system(size: 12))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 42)
                    .background(spec.cardBg, in: IosSquircleShape(radius: 16))
                } else {
                    VStack(alignment: .leading, spacing: 10) {
                        SectionHeaderView(
                            title: "曲目列表（\(tracks.count)）",
                            primaryInk: spec.primaryInk,
                            secondaryInk: spec.secondaryInk
                        )
                        TrackListView(
                            tracks: tracks,
                            accentColor: spec.accentColor,
                            primaryInk: spec.primaryInk,
                            secondaryInk: spec.secondaryInk,
                            hairline: spec.hairline,
                            onOpenArtist: onOpenArtist
                        )
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.bottom, 146)
        }
    }

    @ViewBuilder
    private var heroHeaderCard: some View {
        let coverSize: CGFloat = isWide ? 168 : 118
        HStack(alignment: .bottom, spacing: isWide ? 22 : 14) {
            ArtworkThumbnailView(urlString: coverUrl, cornerRadius: 16)
                .frame(width: coverSize, height: coverSize)
                .clipShape(IosSquircleShape(radius: 16))
                .overlay(
                    IosSquircleShape(radius: 16)
                        .strokeBorder(spec.hairline, lineWidth: 0.8)
                )
                .shadow(color: Color.black.opacity(spec.isDark ? 0.36 : 0.14), radius: 16, y: 8)

            VStack(alignment: .leading, spacing: 8) {
                Text(badgeText)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(spec.secondaryInk)
                    .padding(.horizontal, 9)
                    .padding(.vertical, 3)
                    .background(spec.chipBg, in: Capsule())

                Text(title)
                    .font(.system(size: isWide ? 24 : 18, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(2)

                if !subtitle.isEmpty {
                    Text(subtitle)
                        .font(.system(size: 12.5))
                        .foregroundColor(spec.secondaryInk)
                        .lineLimit(2)
                }

                HStack(spacing: 10) {
                    Button(action: {
                        if !tracks.isEmpty {
                            audio.playTracks(tracks, startIndex: 0)
                        } else {
                            audio.showToast("当前暂无可播放曲目")
                        }
                    }) {
                        HStack(spacing: 6) {
                            Image(systemName: "play.fill")
                                .font(.system(size: 12, weight: .bold))
                            Text("播放全部")
                                .font(.system(size: 13, weight: .semibold))
                        }
                        .foregroundColor(spec.accentForegroundInk)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8.5)
                        .background(spec.accentColor, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .disabled(tracks.isEmpty)

                    if !tracks.isEmpty {
                        Button(action: {
                            for song in tracks {
                                audio.addToQueue(song)
                            }
                            audio.showToast("已将 \(tracks.count) 首曲目加入播放列表")
                        }) {
                            Text("加入队列")
                                .font(.system(size: 12.5, weight: .medium))
                                .foregroundColor(spec.primaryInk)
                                .padding(.horizontal, 14)
                                .padding(.vertical, 8.5)
                                .codaLiquidGlass(in: Capsule(), interactive: true)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                }
                .padding(.top, 2)
            }

            Spacer(minLength: 0)
        }
    }
}
