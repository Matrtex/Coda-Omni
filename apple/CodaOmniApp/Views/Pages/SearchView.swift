// Apple 全端聚合搜索页视图：按平台实时随机热搜词横滑羽化带 + 本地与多平台联合检索，遵循单一液态玻璃光学基准。

import SwiftUI

struct SearchView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var searchKeyword: String
    let searchResults: [SongModel]
    let authPlatforms: [PlatformAccountSummary]
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onSearch: (String) async -> Void

    @State private var selectedSourceId = "aggregate"
    @State private var hotKeywords: [String] = []
    @State private var discoveryTopic = ""
    @State private var discoveryTracks: [SongModel] = []
    @State private var isLoadingDiscovery = false

    private var platformChips: [(id: String, label: String, iconUrl: String?, brandColor: String?, glyph: String?)] {
        var list: [(id: String, label: String, iconUrl: String?, brandColor: String?, glyph: String?)] = [
            ("aggregate", "综合", nil, nil, nil)
        ]
        for pf in authPlatforms where pf.enabled {
            list.append((pf.sourceId, pf.shortName, pf.iconUrl, pf.brandColor, pf.glyph))
        }
        return list
    }

    var body: some View {
        let trimmedKeyword = searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines)
        let isSearching = !trimmedKeyword.isEmpty

        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(isWide ? (isSearching ? "搜索「\(trimmedKeyword)」" : "新发现") : "搜索")
                        .font(.system(size: isWide ? 32 : 28, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                        .lineLimit(1)
                    Spacer(minLength: 8)
                    if isWide && isSearching {
                        Button(action: { searchKeyword = "" }) {
                            Text("返回新发现")
                                .font(.system(size: 12.5, weight: .medium))
                                .foregroundColor(spec.primaryInk)
                                .padding(.horizontal, 13)
                                .padding(.vertical, 6)
                                .background(spec.chipBg, in: Capsule())
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                }
                .padding(.trailing, isWide ? 44 : 122)

                if !isWide {
                    HStack(spacing: 10) {
                        HStack(spacing: 8) {
                            Image(systemName: "magnifyingglass")
                                .foregroundColor(spec.secondaryInk)
                            TextField("搜索歌曲、歌手或专辑...", text: $searchKeyword)
                                .textFieldStyle(.plain)
                                .foregroundColor(spec.primaryInk)
                                .onSubmit { Task { await onSearch(selectedSourceId) } }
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

                        Button(action: { Task { await onSearch(selectedSourceId) } }) {
                            Text("搜索")
                                .font(.system(size: 14, weight: .semibold))
                                .padding(.horizontal, 18)
                                .padding(.vertical, 11)
                                .background(spec.accentColor, in: Capsule())
                                .foregroundColor(spec.accentForegroundInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                }

                // 按平台实时随机热搜词单行横向滚动胶囊带（仅浏览新发现态展示，进入搜索结果后自动隐藏）
                if !isSearching && !hotKeywords.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(hotKeywords, id: \.self) { kw in
                                Button(action: {
                                    searchKeyword = kw
                                    Task { await onSearch(selectedSourceId) }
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
                                Task {
                                    if searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                        await reloadHotKeywords()
                                    } else {
                                        await onSearch(chip.id)
                                    }
                                }
                            }) {
                                HStack(spacing: 6) {
                                    if chip.id != "aggregate" {
                                        PlatformLogoView(
                                            sourceId: chip.id,
                                            name: chip.label,
                                            iconUrl: chip.iconUrl,
                                            brandColorHex: chip.brandColor,
                                            glyph: chip.glyph,
                                            size: 16,
                                            radius: 4.5
                                        )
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
                        if isLoadingDiscovery && !isSearching {
                            ProgressView()
                                .tint(spec.accentColor)
                            Text("正在加载多平台热搜与随机发现…")
                                .font(.system(size: 13))
                                .foregroundColor(spec.secondaryInk)
                        } else {
                            Image(systemName: "magnifyingglass")
                                .font(.system(size: 24, weight: .medium))
                                .foregroundColor(spec.secondaryInk)
                            Text(!isSearching
                                 ? "轻点上方热门搜索词，或输入歌名、歌手与专辑开始聚合检索"
                                 : "未找到相关曲目，可尝试更换关键词或切换平台")
                                .font(.system(size: 13))
                                .foregroundColor(spec.secondaryInk)
                        }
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
                        hairline: spec.hairline,
                        showSourceBadge: selectedSourceId == "aggregate",
                        authPlatforms: authPlatforms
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
        isLoadingDiscovery = true
        let fetched = await audio.bridge.fetchHotSearchKeywords(sourceId: selectedSourceId)
        if !fetched.isEmpty {
            hotKeywords = fetched
            if searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                await loadRandomDiscovery(force: true)
            }
        }
        isLoadingDiscovery = false
    }

    private func loadRandomDiscovery(force: Bool) async {
        if !force && !discoveryTracks.isEmpty { return }
        let pool = hotKeywords.filter { $0 != discoveryTopic }
        let source = pool.isEmpty ? hotKeywords : pool
        guard let picked = source.randomElement() else { return }
        discoveryTopic = picked
        let fetched = await audio.bridge.aggregateSearchSongs(keyword: picked, sourceId: selectedSourceId)
        discoveryTracks = fetched.shuffled()
    }
}
