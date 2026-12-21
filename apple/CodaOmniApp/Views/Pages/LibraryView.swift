// Apple 全端音乐库与听歌报告页视图：展示三联统计卡片、我喜欢的音乐与最近播放列表。

import SwiftUI

struct LibraryView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let pagePadding: CGFloat
    let accentColor: Color
    let primaryInk: Color
    let secondaryInk: Color
    let hairline: Color

    var body: some View {
        let report = audio.report
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
                Text("音乐库")
                    .font(.system(size: 32, weight: .bold))
                    .foregroundColor(primaryInk)

                HStack(spacing: 12) {
                    statBox(value: "\(report.totalPlays)", label: "累计播放")
                    statBox(value: "\(report.totalMinutes)", label: "收听分钟")
                    statBox(value: report.topArtist, label: "最常听歌手")
                }

                SectionHeaderView(
                    title: "我喜欢的音乐（\(audio.favorites.count)）",
                    primaryInk: primaryInk,
                    secondaryInk: secondaryInk
                )
                if !audio.favorites.isEmpty {
                    TrackListView(
                        tracks: audio.favorites,
                        accentColor: accentColor,
                        primaryInk: primaryInk,
                        secondaryInk: secondaryInk,
                        hairline: hairline
                    )
                }

                SectionHeaderView(
                    title: "最近播放（\(audio.history.count)）",
                    primaryInk: primaryInk,
                    secondaryInk: secondaryInk
                )
                if !audio.history.isEmpty {
                    TrackListView(
                        tracks: audio.history.map { $0.song },
                        accentColor: accentColor,
                        primaryInk: primaryInk,
                        secondaryInk: secondaryInk,
                        hairline: hairline
                    )
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 18)
            .padding(.bottom, 136)
        }
    }

    private func statBox(value: String, label: String) -> some View {
        VStack(spacing: 4) {
            Text(value)
                .font(.system(size: 20, weight: .bold))
                .foregroundColor(accentColor)
                .lineLimit(1)
            Text(label)
                .font(.system(size: 11.5))
                .foregroundColor(secondaryInk)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 14)
        .padding(.horizontal, 8)
        .codaLiquidGlass(in: RoundedRectangle(cornerRadius: 18, style: .continuous), interactive: false)
    }
}
