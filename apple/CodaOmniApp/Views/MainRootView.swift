// Apple 全端自适应主视图：支持 macOS/iPad 侧边栏、iPhone/iPod touch 紧凑底栏、聚合搜索、音乐库、听歌报告、插件中心与横屏 Cover Flow。

import SwiftUI
import UniformTypeIdentifiers

struct MainRootView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @State private var localTracks: [SongModel] = []
    @State private var recommendTracks: [SongModel] = []
    @State private var searchResults: [SongModel] = []
    @State private var plugins: [PluginSummaryModel] = []
    @State private var bridgeOnline = false
    @State private var bridgeInput = ""
    @State private var searchKeyword = ""
    @State private var sandboxCheckResult = "尚未执行本地沙盒自检"
    @State private var showImporter = false
    @State private var showNowPlaying = false
    @State private var selectedTab = 0

    private let accentColor = Color(red: 0.988, green: 0.235, blue: 0.267)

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
                Color(red: 0.047, green: 0.051, blue: 0.071).ignoresSafeArea()

                if isLandscapeCompact && !allLibraryTracks.isEmpty {
                    CoverFlowView(tracks: allLibraryTracks) { idx in
                        audio.playTracks(allLibraryTracks, startIndex: idx)
                    }
                } else if isWide {
                    HStack(spacing: 0) {
                        sidebarView
                        Divider().background(Color.white.opacity(0.08))
                        activePageContent(pagePadding: pagePad)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                } else {
                    TabView(selection: $selectedTab) {
                        homeContent(pagePadding: pagePad)
                            .tabItem { Label("推荐", systemImage: "house.fill") }
                            .tag(0)

                        searchContent(pagePadding: pagePad)
                            .tabItem { Label("搜索", systemImage: "magnifyingglass") }
                            .tag(1)

                        CoverFlowView(tracks: allLibraryTracks) { idx in
                            audio.playTracks(allLibraryTracks, startIndex: idx)
                        }
                        .tabItem { Label("封面流", systemImage: "square.stack.3d.forward.dottedline") }
                        .tag(2)

                        libraryAndReportContent(pagePadding: pagePad)
                            .tabItem { Label("音乐库", systemImage: "music.note.list") }
                            .tag(3)

                        pluginsAndSettingsContent(pagePadding: pagePad)
                            .tabItem { Label("插件", systemImage: "puzzlepiece.extension.fill") }
                            .tag(4)
                    }
                    .accentColor(accentColor)
                }

                if let song = audio.currentSong {
                    floatingMiniBar(song: song, compact: compact)
                        .padding(.horizontal, compact ? 10 : 18)
                        .padding(.bottom, isWide ? 16 : 56)
                }
            }
        }
        .onAppear {
            bridgeInput = audio.bridge.baseUrl
            Task { await refreshBridge() }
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

    private var sidebarView: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Coda-Omni")
                    .font(.title2.bold())
                    .foregroundColor(.white)
                Text(bridgeOnline ? "桥接在线 · \(plugins.count) 插件" : "离线本地模式")
                    .font(.caption)
                    .foregroundColor(bridgeOnline ? .green : .white.opacity(0.6))
            }
            .padding(.bottom, 12)

            navItem(title: "推荐与本地", icon: "house.fill", tag: 0)
            navItem(title: "聚合搜索", icon: "magnifyingglass", tag: 1)
            navItem(title: "3D Cover Flow", icon: "square.stack.3d.forward.dottedline", tag: 2)
            navItem(title: "音乐库与报告", icon: "chart.bar.fill", tag: 3)
            navItem(title: "插件与网关", icon: "puzzlepiece.extension.fill", tag: 4)

            Spacer()

            Text(audio.statusText)
                .font(.caption2)
                .foregroundColor(.white.opacity(0.58))
                .lineLimit(3)
        }
        .padding(18)
        .frame(width: 224)
        .background(Color.white.opacity(0.04))
    }

    private func navItem(title: String, icon: String, tag: Int) -> some View {
        Button(action: { selectedTab = tag }) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .frame(width: 20)
                Text(title)
                    .font(.subheadline.weight(.medium))
                Spacer()
            }
            .foregroundColor(selectedTab == tag ? .white : .white.opacity(0.72))
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(
                selectedTab == tag ? accentColor.opacity(0.28) : Color.clear,
                in: RoundedRectangle(cornerRadius: 12, style: .continuous)
            )
        }
        .buttonStyle(.plain)
    }

    @ViewBuilder
    private func activePageContent(pagePadding: CGFloat) -> some View {
        switch selectedTab {
        case 1:
            searchContent(pagePadding: pagePadding)
        case 2:
            CoverFlowView(tracks: allLibraryTracks) { idx in
                audio.playTracks(allLibraryTracks, startIndex: idx)
            }
        case 3:
            libraryAndReportContent(pagePadding: pagePadding)
        case 4:
            pluginsAndSettingsContent(pagePadding: pagePadding)
        default:
            homeContent(pagePadding: pagePadding)
        }
    }

    private func homeContent(pagePadding: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("Coda-Omni")
                    .font(.system(size: 28, weight: .bold))
                    .foregroundColor(.white)

                VStack(alignment: .leading, spacing: 10) {
                    Text("好的音乐，没有“围墙”。")
                        .font(.headline)
                        .foregroundColor(.white)
                    Text("Apple 全端原生（支持 iPhone / iPad / iPod touch iOS 15+ / macOS）。纯净宿主，不内置任何第三方商业平台插件。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.72))

                    HStack(spacing: 10) {
                        Button(action: { showImporter = true }) {
                            Label("导入本地音频", systemImage: "folder.badge.plus")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 14)
                                .padding(.vertical, 9)
                                .background(accentColor)
                                .foregroundColor(.white)
                                .clipShape(Capsule())
                        }
                        .buttonStyle(.plain)

                        Button(action: { Task { await refreshBridge() } }) {
                            Label(bridgeOnline ? "刷新推荐" : "重连 Bridge", systemImage: "arrow.clockwise")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 14)
                                .padding(.vertical, 9)
                                .background(Color.white.opacity(0.12))
                                .foregroundColor(.white)
                                .clipShape(Capsule())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(18)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))

                if !recommendTracks.isEmpty {
                    sectionTitle("插件推荐曲目（\(recommendTracks.count)）")
                    trackListView(tracks: recommendTracks)
                }

                sectionTitle("本地离线曲库（\(localTracks.count)）")
                if localTracks.isEmpty {
                    Text("暂未导入本地音频，可点击上方按钮选择 MP3 / FLAC / M4A / WAV 文件离线播放。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.55))
                } else {
                    trackListView(tracks: localTracks)
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
    }

    private func searchContent(pagePadding: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("聚合搜索")
                    .font(.title2.bold())
                    .foregroundColor(.white)

                HStack(spacing: 10) {
                    TextField("搜索曲目、歌手或专辑...", text: $searchKeyword)
                        .textFieldStyle(.plain)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(Color.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 12))
                        .foregroundColor(.white)
                        .onSubmit { Task { await performSearch() } }

                    Button(action: { Task { await performSearch() } }) {
                        Text("搜索")
                            .font(.subheadline.weight(.semibold))
                            .padding(.horizontal, 16)
                            .padding(.vertical, 10)
                            .background(accentColor, in: RoundedRectangle(cornerRadius: 12))
                            .foregroundColor(.white)
                    }
                    .buttonStyle(.plain)
                }

                if searchResults.isEmpty {
                    Text("输入关键词搜索本机曲库及自托管 Bridge 中已启用的外部插件音源。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.55))
                } else {
                    trackListView(tracks: searchResults)
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
    }

    private func libraryAndReportContent(pagePadding: CGFloat) -> some View {
        let report = audio.report
        return ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("音乐库与听歌报告")
                    .font(.title2.bold())
                    .foregroundColor(.white)

                HStack(spacing: 12) {
                    statBox(value: "\(report.totalPlays)", label: "累计播放次")
                    statBox(value: "\(report.totalMinutes)", label: "收听分钟")
                    statBox(value: report.topArtist, label: "最常听歌手")
                }

                sectionTitle("我喜欢的音乐（\(audio.favorites.count)）")
                if audio.favorites.isEmpty {
                    Text("在正在播放页面点击红心即可收藏喜爱的曲目。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.55))
                } else {
                    trackListView(tracks: audio.favorites)
                }

                sectionTitle("最近播放（\(audio.history.count)）")
                if audio.history.isEmpty {
                    Text("播放超过 3 秒的曲目将自动计入听歌报告。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.55))
                } else {
                    trackListView(tracks: audio.history.map { $0.song })
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
    }

    private func pluginsAndSettingsContent(pagePadding: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("插件中心与网关设置")
                    .font(.title2.bold())
                    .foregroundColor(.white)

                VStack(alignment: .leading, spacing: 10) {
                    Text("自托管 Coda-Omni Bridge 地址")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(.white)
                    HStack(spacing: 10) {
                        TextField("http://127.0.0.1:4318", text: $bridgeInput)
                            .textFieldStyle(.plain)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 9)
                            .background(Color.white.opacity(0.1), in: RoundedRectangle(cornerRadius: 10))
                            .foregroundColor(.white)

                        Button(action: {
                            audio.bridge.baseUrl = bridgeInput
                            Task { await refreshBridge() }
                        }) {
                            Text("连接")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 14)
                                .padding(.vertical, 9)
                                .background(accentColor, in: RoundedRectangle(cornerRadius: 10))
                                .foregroundColor(.white)
                        }
                        .buttonStyle(.plain)
                    }
                    Text(bridgeOnline ? "当前状态：Bridge 在线（已加载 \(plugins.count) 个插件）" : "当前状态：Bridge 未连接，已自动使用本机离线模式")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.68))
                }
                .padding(16)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                VStack(alignment: .leading, spacing: 10) {
                    Text("本机 JavaScriptCore 沙盒自检")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(.white)
                    Text(sandboxCheckResult)
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.75))
                    Button(action: runLocalSandboxSelfTest) {
                        Label("验证 .codaplugin 原生沙盒", systemImage: "checkmark.shield")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .background(Color.white.opacity(0.14), in: Capsule())
                            .foregroundColor(.white)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
                .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                sectionTitle("Bridge 已启用插件（\(plugins.count)）")
                if plugins.isEmpty {
                    Text("纯净宿主不内置或发布第三方商业平台插件。请在 Bridge 中手动导入外部 .codaplugin 或洛雪音源脚本。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.62))
                } else {
                    ForEach(plugins) { plugin in
                        HStack {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("\(plugin.name) v\(plugin.version)")
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundColor(.white)
                                Text("模式：\(plugin.mode) · \(plugin.active ? "运行中" : "已停用")")
                                    .font(.caption)
                                    .foregroundColor(.white.opacity(0.62))
                            }
                            Spacer()
                        }
                        .padding(14)
                        .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
    }

    private func sectionTitle(_ title: String) -> some View {
        Text(title)
            .font(.headline)
            .foregroundColor(.white)
    }

    private func statBox(value: String, label: String) -> some View {
        VStack(spacing: 4) {
            Text(value)
                .font(.headline.bold())
                .foregroundColor(accentColor)
                .lineLimit(1)
            Text(label)
                .font(.caption2)
                .foregroundColor(.white.opacity(0.68))
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 14)
        .padding(.horizontal, 8)
        .background(Color.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 14))
    }

    private func trackListView(tracks: [SongModel]) -> some View {
        LazyVStack(spacing: 8) {
            ForEach(Array(tracks.enumerated()), id: \.element.id) { idx, song in
                HStack(spacing: 12) {
                    Button(action: { audio.playTracks(tracks, startIndex: idx) }) {
                        HStack(spacing: 12) {
                            Text("\(idx + 1)")
                                .font(.caption.monospacedDigit())
                                .foregroundColor(.white.opacity(0.5))
                                .frame(width: 24)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(song.title)
                                    .font(.subheadline.weight(.medium))
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(.caption)
                                    .foregroundColor(.white.opacity(0.62))
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                    }
                    .buttonStyle(.plain)

                    Button(action: { audio.enqueueNext(song) }) {
                        Image(systemName: "text.badge.plus")
                            .font(.caption)
                            .foregroundColor(.white.opacity(0.72))
                            .padding(8)
                    }
                    .buttonStyle(.plain)
                }
                .padding(.vertical, 8)
                .padding(.horizontal, 12)
                .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
            }
        }
    }

    private func floatingMiniBar(song: SongModel, compact: Bool) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(compact ? .caption.weight(.semibold) : .subheadline.weight(.semibold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Text("\(song.artistText) · \(audio.qualityLabel)")
                    .font(.caption2)
                    .foregroundColor(.white.opacity(0.68))
                    .lineLimit(1)
            }
            Spacer()
            Button(action: { audio.togglePlayPause() }) {
                Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                    .foregroundColor(.white)
                    .frame(width: 36, height: 36)
                    .background(accentColor, in: Circle())
            }
            .buttonStyle(.plain)
            Button(action: { audio.playNext(manual: true) }) {
                Image(systemName: "forward.fill")
                    .foregroundColor(.white)
                    .frame(width: 32, height: 32)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .frame(height: compact ? 54 : 64)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .onTapGesture { showNowPlaying = true }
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

    private func runLocalSandboxSelfTest() {
        #if canImport(JavaScriptCore)
        let manifest = PluginManifestModel(
            coda: 1,
            id: "self-check-demo",
            version: "1.0.0",
            main: "index.js",
            hosts: ["api.example.com"]
        )
        let script = """
        module.exports = {
            activate: function(host) {
                host.sources.register({ id: 'self-check-source', name: '自检音源' });
            }
        };
        """
        do {
            let runtime = try PluginSandboxRuntime(manifest: manifest, scriptSource: script)
            runtime.activate()
            let okHost = runtime.isHostAllowed("https://api.example.com/v1") && !runtime.isHostAllowed("https://evil.test")
            sandboxCheckResult = "通过 · 已注册音源 \(runtime.registeredSourceIds.count) 个，白名单校验 \(okHost ? "正常" : "异常")"
        } catch {
            sandboxCheckResult = "沙盒异常：\(error.localizedDescription)"
        }
        #else
        sandboxCheckResult = "当前系统不支持 JavaScriptCore"
        #endif
    }
}
