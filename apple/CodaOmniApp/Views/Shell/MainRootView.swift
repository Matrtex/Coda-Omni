// Apple 全端液态玻璃自适应主外壳：统筹侧边栏/胶囊底栏切换、横屏 Cover Flow、悬浮迷你播放条与文件导入。

import SwiftUI
import UniformTypeIdentifiers

struct MainRootView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @State private var localTracks: [SongModel] = []
    @State private var recommendTracks: [SongModel] = []
    @State private var searchResults: [SongModel] = []
    @State private var plugins: [PluginSummaryModel] = []
    @State private var bridgeOnline = false
    @State private var bridgeInput = ""
    @State private var searchKeyword = ""
    @State private var showImporter = false
    @State private var showNowPlaying = false
    @State private var selectedTab = 0

    private let accentColor = Color(red: 0.98, green: 0.176, blue: 0.282)
    private var pageBg: Color {
        colorScheme == .light ? Color.white : Color(red: 0.04, green: 0.043, blue: 0.062)
    }
    private var primaryInk: Color { colorScheme == .light ? Color(red: 0.08, green: 0.09, blue: 0.12) : .white }
    private var secondaryInk: Color { colorScheme == .light ? Color(red: 0.42, green: 0.44, blue: 0.5) : .white.opacity(0.6) }
    private var cardBg: Color { colorScheme == .light ? Color.black.opacity(0.035) : Color.white.opacity(0.055) }
    private var chipBg: Color { colorScheme == .light ? Color.black.opacity(0.06) : Color.white.opacity(0.11) }
    private var hairline: Color { colorScheme == .light ? Color.black.opacity(0.07) : Color.white.opacity(0.08) }

    private var allLibraryTracks: [SongModel] {
        localTracks + recommendTracks
    }

    var body: some View {
        GeometryReader { geo in
            let isLandscapeCompact = geo.size.width > geo.size.height && geo.size.height < 430
            let isWide = geo.size.width >= 760
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let pagePad = DeviceProfile.horizontalPagePadding(width: geo.size.width)

            ZStack(alignment: .bottom) {
                pageBg.ignoresSafeArea()

                if isLandscapeCompact && !allLibraryTracks.isEmpty {
                    CoverFlowView(tracks: allLibraryTracks) { idx in
                        audio.playTracks(allLibraryTracks, startIndex: idx)
                    }
                } else if isWide {
                    HStack(spacing: 0) {
                        SidebarView(
                            selectedTab: $selectedTab,
                            bridgeOnline: bridgeOnline,
                            pluginCount: plugins.count,
                            accentColor: accentColor,
                            primaryInk: primaryInk,
                            secondaryInk: secondaryInk,
                            chipBg: chipBg,
                            onImportLocal: { showImporter = true }
                        )
                        .padding(.vertical, 10)
                        .padding(.leading, 10)

                        activePageContent(pagePadding: pagePad, isWide: true)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                } else {
                    activePageContent(pagePadding: pagePad, isWide: false)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                VStack(spacing: compact ? 8 : 10) {
                    if let song = audio.currentSong {
                        FloatingMiniBarView(
                            song: song,
                            compact: compact,
                            isWide: isWide,
                            primaryInk: primaryInk,
                            secondaryInk: secondaryInk,
                            onTapOpen: { showNowPlaying = true }
                        )
                    }
                    if !isWide && !(isLandscapeCompact && !allLibraryTracks.isEmpty) {
                        LiquidGlassFloatingTabBar(
                            selectedTab: $selectedTab,
                            compact: compact,
                            accentColor: accentColor
                        )
                    }
                }
                .padding(.leading, isWide ? 248 : (compact ? 10 : 14))
                .padding(.trailing, compact ? 10 : 14)
                .padding(.bottom, isWide ? 14 : (compact ? 8 : 12))
            }
        }
        .onAppear {
            bridgeInput = audio.bridge.baseUrl
            if ShowcaseLaunchOptions.isDemoShowcase {
                let demos = ShowcaseSeed.demoSongs()
                localTracks = demos
                plugins = ShowcaseSeed.demoPlugins()
                audio.applyDemoShowcase(songs: demos)
                selectedTab = ShowcaseLaunchOptions.initialTab
                if ShowcaseLaunchOptions.openNowPlayingOnLaunch {
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                        showNowPlaying = true
                    }
                }
            } else {
                Task { await refreshBridge() }
            }
        }
        .sheet(isPresented: $showNowPlaying) {
            NowPlayingSheetView()
                .environmentObject(audio)
        }
        .fileImporter(isPresented: $showImporter, allowedContentTypes: [.audio], allowsMultipleSelection: true) { result in
            if case .success(let urls) = result {
                let imported = urls.map { url in
                    SongModel(
                        id: UUID().uuidString,
                        sourceId: "local",
                        title: url.deletingPathExtension().lastPathComponent,
                        artistText: "本地离线音频",
                        localFileUrl: url
                    )
                }
                localTracks.insert(contentsOf: imported, at: 0)
                audio.statusText = "已导入 \(imported.count) 首本地音频"
            }
        }
    }

    @ViewBuilder
    private func activePageContent(pagePadding: CGFloat, isWide: Bool) -> some View {
        switch selectedTab {
        case 1:
            SearchView(
                searchKeyword: $searchKeyword,
                searchResults: searchResults,
                pagePadding: pagePadding,
                accentColor: accentColor,
                primaryInk: primaryInk,
                secondaryInk: secondaryInk,
                hairline: hairline,
                onSearch: performSearch
            )
        case 2:
            CoverFlowView(tracks: allLibraryTracks) { idx in
                audio.playTracks(allLibraryTracks, startIndex: idx)
            }
        case 3:
            LibraryView(
                pagePadding: pagePadding,
                accentColor: accentColor,
                primaryInk: primaryInk,
                secondaryInk: secondaryInk,
                hairline: hairline
            )
        case 4:
            PlatformsView(
                plugins: $plugins,
                bridgeOnline: $bridgeOnline,
                bridgeInput: $bridgeInput,
                pagePadding: pagePadding,
                onRefresh: refreshBridge
            )
        default:
            HomeView(
                tracks: allLibraryTracks,
                pagePadding: pagePadding,
                isWide: isWide,
                accentColor: accentColor,
                primaryInk: primaryInk,
                secondaryInk: secondaryInk,
                cardBg: cardBg,
                hairline: hairline,
                onImportLocal: { showImporter = true },
                onRefresh: refreshBridge
            )
        }
    }

    private func refreshBridge() async {
        bridgeOnline = await audio.bridge.checkHealth()
        if bridgeOnline {
            plugins = await audio.bridge.listPlugins()
            recommendTracks = await audio.bridge.fetchRecommend()
            audio.statusText = "已连接 Bridge · \(plugins.count) 个插件在线"
        } else {
            plugins = []
            recommendTracks = []
        }
    }

    private func performSearch() async {
        let kw = searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return }
        var matched = localTracks.filter {
            $0.title.localizedCaseInsensitiveContains(kw) || $0.artistText.localizedCaseInsensitiveContains(kw)
        }
        if bridgeOnline {
            let remote = await audio.bridge.aggregateSearchSongs(keyword: kw)
            matched.append(contentsOf: remote)
        }
        searchResults = matched
    }
}
