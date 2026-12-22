// Apple 全端主页头部标题栏、动态已下载平台声源透镜轨道与加载/空状态卡片组件。

import SwiftUI

struct HomePlatformLensItem: Identifiable {
    let id: String
    let shortName: String
    let fullName: String
    let iconUrl: String?
    let brandColor: String?
    let glyph: String?

    static func build(from platforms: [PlatformAccountSummary]) -> [HomePlatformLensItem] {
        var list = [
            HomePlatformLensItem(id: "aggregate", shortName: "全部", fullName: "主页", iconUrl: nil, brandColor: nil, glyph: nil)
        ]
        for pf in platforms where pf.enabled {
            list.append(
                HomePlatformLensItem(
                    id: pf.sourceId,
                    shortName: pf.shortName,
                    fullName: pf.name,
                    iconUrl: pf.iconUrl,
                    brandColor: pf.brandColor,
                    glyph: pf.glyph
                )
            )
        }
        return list
    }
}

struct HomeHeaderSectionView: View {
    let headerTitle: String
    let selectedSourceId: String
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onSelectSource: (String) -> Void
    let onImportLocal: () -> Void
    let onRefresh: () async -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 10) {
                Text(headerTitle)
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(1)

                if selectedSourceId != "aggregate" {
                    Button(action: { onSelectSource("aggregate") }) {
                        Text("返回全部")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4)
                            .background(spec.chipBg, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                Spacer(minLength: 0)

                if isWide {
                    actionButtons
                        .padding(.trailing, 44)
                }
            }
            .padding(.trailing, isWide ? 0 : 122)

            if !isWide {
                HStack(spacing: 8) {
                    Text(selectedSourceId == "aggregate" ? "本地无损播放 · 按需下载扩展声源" : "当前声源精选")
                        .font(.system(size: 12))
                        .foregroundColor(spec.secondaryInk)
                    Spacer()
                    actionButtons
                }
            }

            Rectangle()
                .fill(spec.hairline)
                .frame(height: 0.7)
        }
    }

    private var actionButtons: some View {
        HStack(spacing: 8) {
            Button(action: onImportLocal) {
                Image(systemName: "folder.badge.plus")
                    .font(.system(size: 14.5, weight: .medium))
                    .foregroundColor(spec.primaryInk)
                    .frame(width: 34, height: 34)
                    .codaLiquidGlass(in: Circle(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .help("导入本地无损音频")

            Button(action: { Task { await onRefresh() } }) {
                Image(systemName: "arrow.clockwise")
                    .font(.system(size: 13.5, weight: .medium))
                    .foregroundColor(spec.primaryInk)
                    .frame(width: 34, height: 34)
                    .codaLiquidGlass(in: Circle(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .help("刷新推荐")
        }
    }
}

struct HomeCompactPlatformRailView: View {
    let selectedSourceId: String
    let authPlatforms: [PlatformAccountSummary]
    let spec: CodaLiquidGlassSpec
    let onSelectSource: (String) -> Void

    var body: some View {
        let items = HomePlatformLensItem.build(from: authPlatforms)
        if items.count > 1 {
            ScrollViewReader { proxy in
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 7) {
                        ForEach(items) { item in
                            let active = selectedSourceId == item.id
                            Button(action: {
                                withAnimation(.spring(response: 0.36, dampingFraction: 0.78)) {
                                    onSelectSource(item.id)
                                    proxy.scrollTo(item.id, anchor: .center)
                                }
                            }) {
                                HStack(spacing: 6) {
                                    if item.id == "aggregate" {
                                        CodaIconView(
                                            kind: .allPlatforms,
                                            color: active ? spec.primaryInk : spec.secondaryInk,
                                            size: 14,
                                            isActive: active
                                        )
                                    } else {
                                        PlatformLogoView(
                                            sourceId: item.id,
                                            name: item.shortName,
                                            iconUrl: item.iconUrl,
                                            brandColorHex: item.brandColor,
                                            glyph: item.glyph,
                                            size: 19,
                                            radius: 5.5
                                        )
                                    }
                                    Text(item.shortName)
                                        .font(.system(size: 12, weight: active ? .semibold : .medium))
                                        .foregroundColor(active ? spec.primaryInk : spec.secondaryInk)
                                }
                                .padding(.horizontal, 11)
                                .frame(height: 32)
                                .background {
                                    if active {
                                        IosSquircleShape(radius: 12)
                                            .fill(spec.chipBg)
                                            .overlay(
                                                IosSquircleShape(radius: 12)
                                                    .strokeBorder(spec.edgeTop.opacity(0.42), lineWidth: spec.edgeLineWidth)
                                            )
                                    } else {
                                        IosSquircleShape(radius: 12)
                                            .fill(spec.cardBg)
                                    }
                                }
                            }
                            .buttonStyle(LiquidGlassButtonStyle())
                            .id(item.id)
                        }
                    }
                    .padding(.horizontal, 12)
                }
            }
            .frame(height: 36)
            .mask(
                LinearGradient(
                    stops: [
                        .init(color: .clear, location: 0.0),
                        .init(color: .black, location: 0.06),
                        .init(color: .black, location: 0.92),
                        .init(color: .clear, location: 1.0),
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                )
            )
            .padding(.horizontal, -8)
        }
    }
}

struct HomeEmptyStateCard: View {
    let isLoading: Bool
    let hasPlatforms: Bool
    let spec: CodaLiquidGlassSpec
    let onOpenPlatforms: () -> Void
    let onRefresh: () async -> Void

    var body: some View {
        VStack(spacing: 12) {
            if isLoading {
                ProgressView()
                    .tint(spec.accentColor)
                Text("正在从已下载平台插件聚合推荐音乐…")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                Text("本地沙盒并发请求中，请稍候")
                    .font(.system(size: 11.5))
                    .foregroundColor(spec.secondaryInk)
            } else if !hasPlatforms {
                Image(systemName: "puzzlepiece.extension.fill")
                    .font(.system(size: 28))
                    .foregroundColor(spec.accentColor)
                Text("纯净播放器已就绪")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                Text("Coda-Omni 本体零内置商业平台。可立即导入本地无损音频，或前往「平台与插件中心」按需点击下载你想使用的音乐平台插件。")
                    .font(.system(size: 12))
                    .foregroundColor(spec.secondaryInk)
                    .multilineTextAlignment(.center)
                Button(action: onOpenPlatforms) {
                    Text("前往下载音乐平台插件")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(spec.accentForegroundInk)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                        .background(spec.accentColor, in: Capsule())
                }
                .buttonStyle(LiquidGlassButtonStyle())
            } else {
                Image(systemName: "music.note.house")
                    .font(.system(size: 28))
                    .foregroundColor(spec.secondaryInk)
                Text("开始你的纯净聆听")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(spec.primaryInk)
                Text("点击重新加载已下载平台的推荐歌单，或导入本地无损音频")
                    .font(.system(size: 12))
                    .foregroundColor(spec.secondaryInk)
                    .multilineTextAlignment(.center)
                Button(action: { Task { await onRefresh() } }) {
                    Text("重新加载推荐")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(spec.accentForegroundInk)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 8)
                        .background(spec.accentColor, in: Capsule())
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 36)
        .padding(.horizontal, 18)
        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
        .overlay(
            IosSquircleShape(radius: 16)
                .strokeBorder(spec.hairline, lineWidth: 0.7)
        )
    }
}
