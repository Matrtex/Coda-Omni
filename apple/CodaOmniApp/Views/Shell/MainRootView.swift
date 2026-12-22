// Apple 全端液态玻璃自适应主外壳：统筹侧边栏/胶囊底栏、平台声源联动、顶部雾化、播放列表抽屉、居中轻提示与横屏 Cover Flow。

import SwiftUI
import UniformTypeIdentifiers

struct MainRootView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @State private var localTracks: [SongModel] = []
    @State private var recommendTracks: [SongModel] = []
    @State private var recommendPlaylists: [PlaylistSummaryModel] = []
    @State private var userPlaylists: [PlaylistSummaryModel] = []
    @State private var recommendAlbums: [AlbumSummaryModel] = []
    @State private var authPlatforms: [PlatformAccountSummary] = []
    @State private var searchResults: [SongModel] = []
    @State private var plugins: [PluginSummaryModel] = []
    @State private var selectedSourceId: String = "aggregate"
    @State private var openedPlaylist: PlaylistSummaryModel? = nil
    @State private var bridgeOnline = false
    @State private var isLoadingRecommend = false
    @State private var bridgeInput = ""
    @State private var searchKeyword = ""
    @State private var showImporter = false
    @State private var showQueueDrawer = false
    @AppStorage("coda_theme_mode") private var storedThemeMode: String = "system"
    @State private var showNowPlaying = false
    @State private var selectedTab = 0
    @State private var immersiveArtistHero = false
    @State private var waveTriggerDate: Date? = nil
    @State private var waveOrigin: CGPoint = .zero
    @State private var waveToLight = true
    @State private var waveOldSnapshot: CGImage? = nil

    private var themeOverride: ColorScheme? {
        switch storedThemeMode {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    private var effectiveDark: Bool {
        (themeOverride ?? colorScheme) == .dark
    }

    private var spec: CodaLiquidGlassSpec {
        CodaLiquidGlassSpec.resolved(isDark: effectiveDark)
    }

    private var allLibraryTracks: [SongModel] {
        localTracks + recommendTracks
    }

    private var activeLoggedInPlatform: PlatformAccountSummary? {
        if selectedSourceId != "aggregate",
           let matched = authPlatforms.first(where: { $0.sourceId == selectedSourceId && $0.loggedIn }) {
            return matched
        }
        return authPlatforms.first(where: { $0.loggedIn })
    }

    private var filteredUserPlaylists: [PlaylistSummaryModel] {
        if selectedSourceId == "aggregate" { return userPlaylists }
        return userPlaylists.filter { $0.sourceId == selectedSourceId }
    }

    private var displayedRecommendPlaylists: [PlaylistSummaryModel] {
        let base = selectedSourceId == "aggregate"
            ? recommendPlaylists
            : recommendPlaylists.filter { $0.sourceId == selectedSourceId }
        return base.sorted { lhs, rhs in
            if lhs.isPersonalized != rhs.isPersonalized { return lhs.isPersonalized }
            return false
        }
    }

    private var displayedRecommendAlbums: [AlbumSummaryModel] {
        if selectedSourceId == "aggregate" { return recommendAlbums }
        return recommendAlbums.filter { $0.sourceId == selectedSourceId }
    }

    var body: some View {
        let currentSpec = spec

        GeometryReader { geo in
            let isLandscapeCompact = geo.size.width > geo.size.height && geo.size.height < 430
            let isWide = geo.size.width >= 760
            let compact = DeviceProfile.isCompactIPodTouch(width: geo.size.width)
            let pagePad = DeviceProfile.horizontalPagePadding(width: geo.size.width)
            let inLandscapeCoverFlow = isLandscapeCompact && !allLibraryTracks.isEmpty

            ZStack(alignment: .bottom) {
                currentSpec.pageBg.ignoresSafeArea()

                if inLandscapeCoverFlow {
                    CoverFlowView(tracks: allLibraryTracks) { idx in
                        audio.playTracks(allLibraryTracks, startIndex: idx)
                    }
                } else if isWide {
                    HStack(spacing: 0) {
                        SidebarView(
                            selectedTab: $selectedTab,
                            selectedSourceId: $selectedSourceId,
                            searchKeyword: $searchKeyword,
                            bridgeOnline: bridgeOnline,
                            spec: currentSpec,
                            authPlatforms: authPlatforms,
                            userPlaylists: filteredUserPlaylists,
                            onSearchSubmit: { Task { await performSearch(sourceId: "aggregate") } },
                            onOpenDiscover: {
                                searchKeyword = ""
                                searchResults = []
                                selectedTab = 1
                            },
                            onSelectSource: { selectSource($0) },
                            onOpenPlaylist: { openPlaylistFromSidebar($0) },
                            onImportLocal: { showImporter = true },
                            onToggleTheme: { pt in toggleThemeWithWave(from: pt) }
                        )

                        ZStack(alignment: .topTrailing) {
                            activePageContent(pagePadding: pagePad, isWide: true, currentSpec: currentSpec)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)

                            if !immersiveArtistHero {
                                TopScrollDissolveMist(spec: currentSpec)

                                Button(action: {
                                    withAnimation(.spring(response: 0.34, dampingFraction: 0.78)) {
                                        selectedTab = selectedTab == 5 ? 0 : 5
                                    }
                                }) {
                                    CodaIconView(
                                        kind: .settings,
                                        color: selectedTab == 5 ? currentSpec.accentColor : currentSpec.primaryInk,
                                        size: 16,
                                        isActive: selectedTab == 5
                                    )
                                    .frame(width: 34, height: 34)
                                    .codaLiquidGlass(in: Circle(), interactive: true)
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                                .padding(.top, 14)
                                .padding(.trailing, pagePad)
                            }
                        }
                    }
                } else {
                    ZStack(alignment: .topTrailing) {
                        activePageContent(pagePadding: pagePad, isWide: false, currentSpec: currentSpec)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)

                        if !immersiveArtistHero {
                            TopScrollDissolveMist(spec: currentSpec)

                            // 移动端右上角仅保留深浅主题切换圆钮，设置与本机导入统一收拢至「平台」页
                            GeometryReader { proxy in
                                Button(action: {
                                    let f = proxy.frame(in: .named("codaRootSpace"))
                                    toggleThemeWithWave(from: CGPoint(x: f.midX, y: f.midY))
                                }) {
                                    CodaIconView(
                                        kind: effectiveDark ? .themeLight : .themeDark,
                                        color: currentSpec.primaryInk,
                                        size: 16
                                    )
                                    .frame(width: 34, height: 34)
                                    .codaLiquidGlass(in: Circle(), interactive: true)
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                            }
                            .frame(width: 34, height: 34)
                            .padding(.top, 12)
                            .padding(.trailing, pagePad)
                        }
                    }
                }

                if !inLandscapeCoverFlow {
                    VStack(spacing: compact ? 8 : 10) {
                        FloatingMiniBarView(
                            song: audio.currentSong,
                            compact: compact,
                            isWide: isWide,
                            spec: currentSpec,
                            onTapOpen: {
                                if audio.currentSong != nil {
                                    withAnimation(.spring(response: 0.42, dampingFraction: 0.86)) {
                                        showNowPlaying = true
                                    }
                                } else {
                                    audio.showToast("当前暂无正在播放的音乐，请先选择歌曲")
                                }
                            },
                            onOpenQueue: {
                                withAnimation(.spring(response: 0.36, dampingFraction: 0.84)) {
                                    showQueueDrawer.toggle()
                                }
                            }
                        )

                        if !isWide {
                            LiquidGlassFloatingTabBar(
                                selectedTab: $selectedTab,
                                compact: compact,
                                accentColor: currentSpec.accentColor
                            )
                        }
                    }
                    .padding(.leading, isWide ? 248 : (compact ? 10 : 14))
                    .padding(.trailing, compact ? 10 : 14)
                    .padding(.bottom, isWide ? 14 : (compact ? 8 : 12))
                }

                if showQueueDrawer {
                    PlayQueueDrawerOverlay(
                        isWide: isWide,
                        spec: currentSpec,
                        onGoHome: { selectedTab = 0 },
                        onDismiss: {
                            withAnimation(.easeInOut(duration: 0.22)) {
                                showQueueDrawer = false
                            }
                        }
                    )
                    .environmentObject(audio)
                    .zIndex(40)
                }

                if showNowPlaying {
                    NowPlayingSheetView(onDismiss: {
                        withAnimation(.easeInOut(duration: 0.24)) {
                            showNowPlaying = false
                        }
                    })
                    .environmentObject(audio)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .ignoresSafeArea()
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .zIndex(50)
                }

                CenterLiquidToastOverlay(spec: currentSpec)
                    .environmentObject(audio)
                    .zIndex(90)

                ThemeWaveRippleOverlay(
                    triggerDate: waveTriggerDate,
                    origin: waveOrigin,
                    toLight: waveToLight,
                    oldSnapshot: waveOldSnapshot,
                    onFinished: {
                        waveTriggerDate = nil
                        waveOldSnapshot = nil
                    }
                )
                .zIndex(100)
            }
            .coordinateSpace(name: "codaRootSpace")
            .onPreferenceChange(ImmersiveArtistHeroPreferenceKey.self) { immersiveArtistHero = $0 }
        }
        .codaDisableSystemFocusRing()
        .preferredColorScheme(themeOverride)
        .onAppear {
            bridgeInput = audio.bridge.baseUrl
            if ShowcaseLaunchOptions.isDemoShowcase {
                let demos = ShowcaseSeed.demoSongs()
                localTracks = demos
                plugins = ShowcaseSeed.demoPlugins()
                authPlatforms = ShowcaseSeed.demoPlatforms()
                recommendPlaylists = ShowcaseSeed.demoPlaylists()
                userPlaylists = ShowcaseSeed.demoUserPlaylists()
                recommendAlbums = ShowcaseSeed.demoAlbums()
                bridgeOnline = true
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
                audio.showToast("已导入 \(imported.count) 首本地离线音频")
            }
        }
    }

    @ViewBuilder
    private func activePageContent(pagePadding: CGFloat, isWide: Bool, currentSpec: CodaLiquidGlassSpec) -> some View {
        switch selectedTab {
        case 1:
            SearchView(
                searchKeyword: $searchKeyword,
                searchResults: searchResults,
                authPlatforms: authPlatforms,
                pagePadding: pagePadding,
                isWide: isWide,
                spec: currentSpec,
                onSearch: { srcId in await performSearch(sourceId: srcId) }
            )
        case 2:
            CoverFlowView(tracks: allLibraryTracks) { idx in
                audio.playTracks(allLibraryTracks, startIndex: idx)
            }
        case 3:
            LibraryView(
                userPlaylists: filteredUserPlaylists,
                localTracks: localTracks,
                pagePadding: pagePadding,
                isWide: isWide,
                spec: currentSpec,
                onOpenPlaylist: { openPlaylistFromSidebar($0) },
                onImportLocal: { showImporter = true },
                onOpenDiscover: { selectedTab = 6 }
            )
        case 4:
            PlatformsView(
                plugins: $plugins,
                bridgeOnline: $bridgeOnline,
                bridgeInput: $bridgeInput,
                authPlatforms: $authPlatforms,
                localTracks: localTracks,
                pagePadding: pagePadding,
                isWide: isWide,
                onImportLocal: { showImporter = true },
                onRefresh: refreshBridge
            )
        case 5:
            SettingsView(
                bridge: audio.bridge,
                pagePadding: pagePadding,
                isWide: isWide,
                spec: currentSpec,
                onRefreshBridge: refreshBridge
            )
        case 6:
            DiscoverView(
                authPlatforms: authPlatforms,
                pagePadding: pagePadding,
                isWide: isWide,
                spec: currentSpec,
                onOpenPlatforms: { selectedTab = 4 }
            )
        default:
            HomeView(
                tracks: allLibraryTracks,
                recommendPlaylists: displayedRecommendPlaylists,
                userPlaylists: filteredUserPlaylists,
                recommendAlbums: displayedRecommendAlbums,
                authPlatforms: authPlatforms,
                isLoadingRecommend: isLoadingRecommend,
                selectedSourceId: $selectedSourceId,
                openedPlaylist: $openedPlaylist,
                pagePadding: pagePadding,
                isWide: isWide,
                spec: currentSpec,
                onSelectSource: { selectSource($0) },
                onImportLocal: { showImporter = true },
                onOpenPlatforms: { selectedTab = 4 },
                onRefresh: refreshBridge
            )
        }
    }

    private func selectSource(_ sourceId: String) {
        let next = sourceId.isEmpty ? "aggregate" : sourceId
        selectedSourceId = next
        openedPlaylist = nil
        if !ShowcaseLaunchOptions.isDemoShowcase {
            Task { await refreshForSelectedSource() }
        }
    }

    private func openPlaylistFromSidebar(_ playlist: PlaylistSummaryModel) {
        openedPlaylist = playlist
        selectedTab = 0
    }

    private func toggleThemeWithWave(from origin: CGPoint) {
        let nextToLight = effectiveDark
        waveOldSnapshot = ThemeWindowSnapshotter.captureKeyWindow()
        waveOrigin = origin
        waveToLight = nextToLight
        waveTriggerDate = Date()
        storedThemeMode = nextToLight ? "light" : "dark"
    }

    private func refreshBridge() async {
        isLoadingRecommend = true
        defer { isLoadingRecommend = false }
        bridgeOnline = await audio.bridge.checkHealth()
        plugins = await audio.bridge.listPlugins()
        authPlatforms = await audio.bridge.fetchAuthSummary()
        if selectedSourceId != "aggregate",
           !authPlatforms.contains(where: { $0.sourceId == selectedSourceId && $0.enabled }) {
            selectedSourceId = "aggregate"
        }
        // 并发原子拉取主页推荐与全部已登录平台云端歌单，避免首屏打开跳动
        let pluginFilter = selectedSourceId == "aggregate" ? "" : selectedSourceId
        async let bundleTask = audio.bridge.fetchRecommendBundle(pluginId: pluginFilter)
        async let playlistsTask = fetchAllUserPlaylists(from: authPlatforms)
        let (bundle, syncedPlaylists) = await (bundleTask, playlistsTask)
        recommendTracks = bundle.tracks
        recommendPlaylists = bundle.playlists.sorted { lhs, rhs in
            if lhs.isPersonalized != rhs.isPersonalized { return lhs.isPersonalized }
            return false
        }
        recommendAlbums = bundle.albums
        userPlaylists = syncedPlaylists
        let enabledCount = authPlatforms.filter(\.enabled).count
        audio.statusText = bridgeOnline
            ? "已连接 Bridge · \(plugins.count) 个插件在线"
            : (enabledCount > 0 ? "本地沙盒就绪 · 已加载 \(enabledCount) 个平台插件" : "纯净模式 · 可播本地音频或按需下载平台插件")
    }

    private func refreshForSelectedSource() async {
        isLoadingRecommend = true
        defer { isLoadingRecommend = false }
        let pluginFilter = selectedSourceId == "aggregate" ? "" : selectedSourceId
        async let bundleTask = audio.bridge.fetchRecommendBundle(pluginId: pluginFilter)
        let targetPf = selectedSourceId == "aggregate"
            ? nil
            : authPlatforms.first(where: { $0.sourceId == selectedSourceId && $0.loggedIn && $0.hasLibrary })
        async let plTask = fetchSourcePlaylistsIfNeeded(targetPf)
        let (bundle, fetchedPl) = await (bundleTask, plTask)
        recommendTracks = bundle.tracks
        recommendPlaylists = bundle.playlists.sorted { lhs, rhs in
            if lhs.isPersonalized != rhs.isPersonalized { return lhs.isPersonalized }
            return false
        }
        recommendAlbums = bundle.albums
        if let pf = targetPf, let fetched = fetchedPl {
            var merged = userPlaylists.filter { $0.sourceId != pf.sourceId }
            merged.insert(contentsOf: fetched, at: 0)
            userPlaylists = merged
        }
    }

    private func fetchSourcePlaylistsIfNeeded(_ pf: PlatformAccountSummary?) async -> [PlaylistSummaryModel]? {
        guard let pf else { return nil }
        return await audio.bridge.fetchSourcePlaylists(sourceId: pf.sourceId)
    }

    private func fetchAllUserPlaylists(from platforms: [PlatformAccountSummary]) async -> [PlaylistSummaryModel] {
        let targets = platforms.filter { $0.loggedIn && $0.hasLibrary }
        var collected: [PlaylistSummaryModel] = []
        for pf in targets {
            let items = await audio.bridge.fetchSourcePlaylists(sourceId: pf.sourceId)
            collected.append(contentsOf: items)
        }
        return collected
    }

    private func performSearch(sourceId: String = "aggregate") async {
        let kw = searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return }
        var matched = localTracks.filter {
            $0.title.localizedCaseInsensitiveContains(kw) || $0.artistText.localizedCaseInsensitiveContains(kw)
        }
        let remote = await audio.bridge.aggregateSearchSongs(keyword: kw, sourceId: sourceId)
        matched.append(contentsOf: remote)
        searchResults = matched
    }
}
