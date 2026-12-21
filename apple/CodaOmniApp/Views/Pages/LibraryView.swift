// Apple 全端音乐库与听歌报告页视图：展示三联液态玻璃统计卡片、我喜欢的音乐与最近播放列表。

import SwiftUI

struct LibraryView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec

    var body: some View {
        let report = audio.report
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
                Text("音乐库")
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .padding(.trailing, isWide ? 44 : 122)

                HStack(spacing: 12) {
                    statBox(value: "\(report.totalPlays)", label: "累计播放")
                    statBox(value: "\(report.totalMinutes)", label: "收听分钟")
                    statBox(value: report.topArtist, label: "最常听歌手")
                }

                SectionHeaderView(
                    title: "我喜欢的音乐（\(audio.favorites.count)）",
                    primaryInk: spec.primaryInk,
                    secondaryInk: spec.secondaryInk
                )
                if audio.favorites.isEmpty {
                    emptySectionCard(text: "点击正在播放页的红心按钮，即可收藏喜爱的音乐")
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
