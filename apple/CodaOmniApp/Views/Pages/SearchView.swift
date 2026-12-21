// Apple 全端聚合搜索页视图：按平台实时随机热搜词横滑羽化带 + 本地与多平台联合检索，遵循单一液态玻璃光学基准。

import SwiftUI

struct SearchView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var searchKeyword: String
    let searchResults: [SongModel]
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onSearch: () async -> Void

    @State private var selectedSourceId = "aggregate"
    @State private var hotKeywords: [String] = []
    @State private var discoveryTopic = ""
    @State private var discoveryTracks: [SongModel] = []

    private let platformChips: [(id: String, label: String)] = [
        ("aggregate", "综合"),
        ("netease", "网易云"),
        ("qqmusic", "QQ音乐"),
        ("bilibili", "B站音乐"),
        ("kugou", "酷狗"),
        ("itunes", "Apple"),
    ]

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                Text("搜索")
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .padding(.trailing, isWide ? 44 : 122)

                HStack(spacing: 10) {
                    HStack(spacing: 8) {
                        Image(systemName: "magnifyingglass")
                            .foregroundColor(spec.secondaryInk)
                        TextField("搜索歌曲、歌手或专辑...", text: $searchKeyword)
                            .textFieldStyle(.plain)
                            .foregroundColor(spec.primaryInk)
                            .onSubmit { Task { await onSearch() } }
                        if !searchKeyword.isEmpty {
                            Button(action: { searchKeyword = "" }) {
                                Image(systemName: "xmark.circle.fill")
                                    .font(.system(size: 14))
                                    .foregroundColor(spec.secondaryInk)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 11)
                    .codaLiquidGlass(in: Capsule(), interactive: false)

                    Button(action: { Task { await onSearch() } }) {
                        Text("搜索")
                            .font(.system(size: 14, weight: .semibold))
                            .padding(.horizontal, 18)
                            .padding(.vertical, 11)
                            .background(spec.accentColor, in: Capsule())
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                // 按平台实时随机热搜词单行横向滚动胶囊带（过多自动右侧柔焦羽化渐变引导）
                if !hotKeywords.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(hotKeywords, id: \.self) { kw in
                                Button(action: {
                                    searchKeyword = kw
                                    Task { await onSearch() }
                                }) {
                                    Text(kw)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundColor(spec.primaryInk)
                                        .padding(.horizontal, 13)
                                        .padding(.vertical, 7)
                                        .background(spec.chipBg, in: Capsule())
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                            }
                        }
                        .padding(.trailing, 28)
                    }
                    .modifier(TrailingSoftFadeMask())
                }

                // 平台切换行：切换平台立即随机刷新对应平台的实时热门搜索词
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(platformChips, id: \.id) { chip in
                            let active = selectedSourceId == chip.id
                            Button(action: {
                                selectedSourceId = chip.id
                                Task { await reloadHotKeywords() }
                            }) {
                                HStack(spacing: 6) {
                                    if chip.id != "aggregate" {
                                        PlatformLogoView(sourceId: chip.id, name: chip.label, size: 16, radius: 4.5)
                                    }
                                    Text(chip.label)
                                        .font(.system(size: 12, weight: active ? .semibold : .medium))
                                        .foregroundColor(active ? spec.accentForegroundInk : spec.primaryInk)
                                }
                                .padding(.horizontal, 13)
                                .padding(.vertical, 7)
                                .background(active ? spec.accentColor : spec.cardBg, in: Capsule())
                            }
                            .buttonStyle(LiquidGlassButtonStyle())
                        }
                    }
                    .padding(.trailing, 24)
                }
                .modifier(TrailingSoftFadeMask())

                let displayedTracks = searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                    ? discoveryTracks
                    : searchResults

                if searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !discoveryTopic.isEmpty {
                    HStack {
                        Text("随机探索 · 热门主题「\(discoveryTopic)」")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundColor(spec.secondaryInk)
                        Spacer()
                        Button(action: { Task { await loadRandomDiscovery(force: true) } }) {
                            Text("↻ 换一批")
                                .font(.system(size: 12, weight: .medium))
                                .foregroundColor(spec.accentColor)
                        }
                        .buttonStyle(.plain)
                    }
                }

                if displayedTracks.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "magnifyingglass")
                            .font(.system(size: 24, weight: .medium))
                            .foregroundColor(spec.secondaryInk)
                        Text(searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                             ? "轻点上方热门搜索词，或输入歌名、歌手与专辑开始聚合检索"
                             : "未找到相关曲目，可尝试更换关键词")
                            .font(.system(size: 13))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 44)
                    .background(spec.cardBg, in: IosSquircleShape(radius: 16))
                    .overlay(
                        IosSquircleShape(radius: 16)
                            .strokeBorder(spec.hairline, lineWidth: 0.7)
                    )
                } else {
                    TrackListView(
                        tracks: displayedTracks,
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
        .task { await reloadHotKeywords() }
    }

    private func reloadHotKeywords() async {
        let fetched = await audio.bridge.fetchHotSearchKeywords(sourceId: selectedSourceId)
        if !fetched.isEmpty {
            hotKeywords = fetched
            if searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                await loadRandomDiscovery(force: true)
            }
        }
    }

    private func loadRandomDiscovery(force: Bool) async {
        if !force && !discoveryTracks.isEmpty { return }
        let pool = hotKeywords.filter { $0 != discoveryTopic }
        let source = pool.isEmpty ? hotKeywords : pool
        guard let picked = source.randomElement() else { return }
        discoveryTopic = picked
        let fetched = await audio.bridge.aggregateSearchSongs(keyword: picked)
        discoveryTracks = fetched.shuffled()
    }
}
