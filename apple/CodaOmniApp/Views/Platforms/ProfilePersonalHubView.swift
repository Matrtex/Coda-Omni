// Apple 移动端「我的」页极简个人音乐资产三宫格入口（我喜欢的 / 最近播放 / 本地音乐）与二级曲目跳转页。

import SwiftUI

enum MobileProfileSubpage: Equatable {
    case none
    case liked
    case recent
    case local
    case platforms
    case settings
}

struct ProfilePersonalAssetsCardView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let localTracksCount: Int
    let spec: CodaLiquidGlassSpec
    let onOpenSubpage: (MobileProfileSubpage) -> Void

    var body: some View {
        HStack(spacing: 10) {
            assetTile(
                title: "我喜欢的",
                subtitle: "\(audio.favorites.count) 首",
                icon: .liked,
                tint: spec.isDark ? Color(red: 0.98, green: 0.44, blue: 0.52) : Color(red: 0.88, green: 0.11, blue: 0.28)
            ) {
                onOpenSubpage(.liked)
            }
            assetTile(
                title: "最近播放",
                subtitle: "\(audio.history.count) 首",
                icon: .report,
                tint: spec.isDark ? Color(red: 0.38, green: 0.65, blue: 0.98) : Color(red: 0.15, green: 0.39, blue: 0.92)
            ) {
                onOpenSubpage(.recent)
            }
            assetTile(
                title: "本地音乐",
                subtitle: "\(localTracksCount) 首",
                icon: .localMusic,
                tint: spec.isDark ? Color(red: 0.20, green: 0.83, blue: 0.60) : Color(red: 0.02, green: 0.59, blue: 0.41)
            ) {
                onOpenSubpage(.local)
            }
        }
    }

    private func assetTile(
        title: String,
        subtitle: String,
        icon: CodaIconKind,
        tint: Color,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 8) {
                CodaIconView(kind: icon, color: tint, size: 15)
                    .frame(width: 28, height: 28)
                    .background(tint.opacity(0.15), in: IosSquircleShape(radius: 9))
                VStack(alignment: .leading, spacing: 1) {
                    Text(title)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(spec.primaryInk)
                        .lineLimit(1)
                    Text(subtitle)
                        .font(.system(size: 11.5))
                        .foregroundColor(spec.secondaryInk)
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 12)
            .padding(.vertical, 12)
            .background(spec.cardBg, in: IosSquircleShape(radius: 16))
            .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.6))
        }
        .buttonStyle(LiquidGlassButtonStyle())
    }
}

struct ProfileTrackSubpageView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let title: String
    let emptyTitle: String
    let emptyHint: String
    let tracks: [SongModel]
    let pagePadding: CGFloat
    let spec: CodaLiquidGlassSpec
    var onImportLocal: (() -> Void)? = nil
    let onBack: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Button(action: onBack) {
                    HStack(spacing: 5) {
                        Image(systemName: "chevron.left").font(.system(size: 13, weight: .semibold))
                        Text("\(title) · \(tracks.count)").font(.system(size: 13.5, weight: .semibold))
                    }
                    .foregroundColor(spec.primaryInk)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .background(spec.chipBg, in: Capsule())
                }
                .buttonStyle(.plain)

                Spacer(minLength: 0)

                if let onImportLocal {
                    Button(action: onImportLocal) {
                        Text("导入音频")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 6)
                            .background(spec.chipBg, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                if !tracks.isEmpty {
                    Button(action: { audio.playTracks(tracks, startIndex: 0) }) {
                        Label("播放全部", systemImage: "play.fill")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundColor(spec.accentForegroundInk)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 6)
                            .background(spec.accentColor, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 14)

            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 12) {
                    if tracks.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(emptyTitle)
                                .font(.subheadline.weight(.semibold))
                                .foregroundColor(spec.primaryInk)
                            Text(emptyHint)
                                .font(.caption)
                                .foregroundColor(spec.secondaryInk)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(16)
                        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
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
                .padding(.bottom, 146)
            }
        }
        .gesture(
            DragGesture(minimumDistance: 20).onEnded { value in
                if value.startLocation.x < 34 && value.translation.width > 64 {
                    onBack()
                }
            }
        )
    }
}
