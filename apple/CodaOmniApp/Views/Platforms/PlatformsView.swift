// Apple 全端平台与插件中心视图：顶部显著「可下载音乐平台插件中心（点击下载）」+ 已下载平台账号登录/同步/卸载与移动端设置收纳。

import SwiftUI

struct PlatformsView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var plugins: [PluginSummaryModel]
    @Binding var bridgeOnline: Bool
    @Binding var bridgeInput: String
    @Binding var authPlatforms: [PlatformAccountSummary]
    var localTracks: [SongModel] = []
    let pagePadding: CGFloat
    let isWide: Bool
    var onImportLocal: (() -> Void)? = nil
    let onRefresh: () async -> Void

    @State private var catalogName = "社区扩展目录"
    @State private var discoveryMode = "community"
    @State private var disclaimerAccepted = false
    @State private var showCustomSource = false
    @State private var showDisclaimerAlert = false
    @State private var pendingDownloadAll = false
    @State private var pendingDownloadItem: PluginRepoEntry?
    @State private var hubUrlInput = ""
    @State private var repoEntries: [PluginRepoEntry] = []
    @State private var hubBusy = false
    @State private var downloadingIds: Set<String> = []
    @State private var hubErrorMsg = ""
    @State private var loginPlatform: PlatformAccountSummary?
    @State private var showAdvanced = false
    @State private var activeSubpage: MobileProfileSubpage = .none

    private var spec: CodaLiquidGlassSpec {
        CodaLiquidGlassSpec.resolved(for: colorScheme)
    }

    var body: some View {
        let currentSpec = spec
        Group {
            if !isWide && activeSubpage == .settings {
                VStack(alignment: .leading, spacing: 8) {
                    Button(action: {
                        withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) {
                            activeSubpage = .none
                        }
                    }) {
                        HStack(spacing: 5) {
                            Image(systemName: "chevron.left").font(.system(size: 13, weight: .semibold))
                            Text("返回我的").font(.system(size: 13.5, weight: .semibold))
                        }
                        .foregroundColor(currentSpec.primaryInk)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(currentSpec.chipBg, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .padding(.horizontal, pagePadding)
                    .padding(.top, 14)

                    SettingsView(
                        bridge: audio.bridge,
                        pagePadding: pagePadding,
                        isWide: false,
                        spec: currentSpec,
                        onRefreshBridge: onRefresh
                    )
                }
                .gesture(
                    DragGesture(minimumDistance: 20).onEnded { value in
                        if value.startLocation.x < 34 && value.translation.width > 64 {
                            withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) {
                                activeSubpage = .none
                            }
                        }
                    }
                )
            } else if !isWide && activeSubpage == .liked {
                ProfileTrackSubpageView(
                    title: "我喜欢的音乐",
                    emptyTitle: "还没有收藏的曲目",
                    emptyHint: "在正在播放页点击红心，或在下方登录平台账号后同步喜爱歌单。",
                    tracks: audio.favorites,
                    pagePadding: pagePadding,
                    spec: currentSpec,
                    onBack: { withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) { activeSubpage = .none } }
                )
            } else if !isWide && activeSubpage == .recent {
                ProfileTrackSubpageView(
                    title: "最近播放",
                    emptyTitle: "暂无播放历史",
                    emptyHint: "播放任意曲目后，听歌历史与统计将自动汇聚于此。",
                    tracks: audio.history.map { $0.song },
                    pagePadding: pagePadding,
                    spec: currentSpec,
                    onBack: { withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) { activeSubpage = .none } }
                )
            } else if !isWide && activeSubpage == .local {
                ProfileTrackSubpageView(
                    title: "本地音乐",
                    emptyTitle: "暂未导入本地音频",
                    emptyHint: "支持 FLAC / WAV / ALAC / MP3 / M4A 等本机无损离线音频。",
                    tracks: localTracks,
                    pagePadding: pagePadding,
                    spec: currentSpec,
                    onImportLocal: onImportLocal,
                    onBack: { withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) { activeSubpage = .none } }
                )
            } else if !isWide && activeSubpage == .platforms {
                VStack(alignment: .leading, spacing: 8) {
                    Button(action: {
                        withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) {
                            activeSubpage = .none
                        }
                    }) {
                        HStack(spacing: 5) {
                            Image(systemName: "chevron.left").font(.system(size: 13, weight: .semibold))
                            Text("音乐平台与账号").font(.system(size: 13.5, weight: .semibold))
                        }
                        .foregroundColor(currentSpec.primaryInk)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(currentSpec.chipBg, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .padding(.horizontal, pagePadding)
                    .padding(.top, 14)

                    ScrollView(showsIndicators: false) {
                        platformManagementContent(spec: currentSpec)
                            .padding(.horizontal, pagePadding)
                            .padding(.top, 6)
                            .padding(.bottom, 146)
                    }
                }
                .gesture(
                    DragGesture(minimumDistance: 20).onEnded { value in
                        if value.startLocation.x < 34 && value.translation.width > 64 {
                            withAnimation(.spring(response: 0.30, dampingFraction: 0.84)) { activeSubpage = .none }
                        }
                    }
                )
            } else {
                ScrollView(showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 18) {
                        if isWide {
                            Text("音乐平台与插件中心")
                                .font(.system(size: 32, weight: .bold))
                                .foregroundColor(currentSpec.primaryInk)
                                .padding(.trailing, 44)

                            platformManagementContent(spec: currentSpec)
                        } else {
                            HStack(spacing: 8) {
                                Text("我的")
                                    .font(.system(size: 28, weight: .bold))
                                    .foregroundColor(currentSpec.primaryInk)
                                Spacer(minLength: 0)
                                Button(action: {
                                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) { activeSubpage = .platforms }
                                }) {
                                    CodaIconView(kind: .allPlatforms, color: currentSpec.primaryInk, size: 15)
                                        .frame(width: 34, height: 34)
                                        .codaLiquidGlass(in: Circle(), interactive: true)
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                                Button(action: {
                                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) { activeSubpage = .settings }
                                }) {
                                    CodaIconView(kind: .settings, color: currentSpec.primaryInk, size: 16)
                                        .frame(width: 34, height: 34)
                                        .codaLiquidGlass(in: Circle(), interactive: true)
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                            }
                            .padding(.trailing, 42)

                            mobileHubCard(spec: currentSpec)
                            ProfilePersonalAssetsCardView(
                                localTracksCount: localTracks.count,
                                spec: currentSpec,
                                onOpenSubpage: { target in
                                    withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) {
                                        activeSubpage = target
                                    }
                                }
                            )
                        }
                    }
                    .padding(.horizontal, pagePadding)
                    .padding(.top, isWide ? 18 : 14)
                    .padding(.bottom, 146)
                }
            }
        }
        .onAppear { Task { await reloadPlatforms() } }
        .onChange(of: plugins.count) { _ in Task { await reloadPlatforms() } }
        .onOpenURL { url in
            if url.scheme?.lowercased() == "codaomni" {
                hubUrlInput = url.absoluteString
                Task { await syncHubCatalog() }
            }
        }
        .alert("第三方社区扩展确认", isPresented: $showDisclaimerAlert) {
            Button("取消", role: .cancel) {
                pendingDownloadItem = nil
                pendingDownloadAll = false
            }
            Button("同意并下载") {
                disclaimerAccepted = true
                if pendingDownloadAll {
                    pendingDownloadAll = false
                    Task { await downloadAllPending() }
                } else if let item = pendingDownloadItem {
                    pendingDownloadItem = nil
                    Task { await downloadSingle(item) }
                }
            }
        } message: {
            Text("以下音乐平台扩展由第三方开源社区提供，下载后仅在您本机隔离沙盒中运行。Coda-Omni 本体不内置商业曲库，也不代理或留存任何账号凭据。请遵守各平台用户协议与版权规范。")
        }
        .sheet(item: $loginPlatform) { pf in
            PlatformAuthSheetView(bridge: audio.bridge, platform: pf) { nick in
                audio.statusText = "已登录「\(pf.name)」（\(nick)）"
                audio.showToast("已登录「\(pf.name)」（\(nick)）")
                Task {
                    await reloadPlatforms()
                    await onRefresh()
                }
            }
        }
    }

    private func platformManagementContent(spec: CodaLiquidGlassSpec) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            PluginHubCatalogCardView(
                catalogName: catalogName,
                discoveryMode: discoveryMode,
                repoEntries: repoEntries,
                hubBusy: hubBusy,
                downloadingIds: downloadingIds,
                hubErrorMsg: hubErrorMsg,
                hubUrlInput: $hubUrlInput,
                showCustomSource: $showCustomSource,
                spec: spec,
                onRefresh: { Task { await reloadPlatforms(forceRefresh: true) } },
                onDownloadAll: requestDownloadAll,
                onDownloadOne: requestDownloadSingle,
                onUninstallOne: { id, name in Task { await uninstallSingle(id, name: name) } },
                onApplyCustomSource: { Task { await syncHubCatalog() } },
                onResetDiscovery: { Task { await resetCommunityDiscovery() } }
            )

            if !authPlatforms.isEmpty {
                VStack(alignment: .leading, spacing: 10) {
                    Text("已安装平台与账号（\(authPlatforms.count)）")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(spec.secondaryInk)
                    ForEach(authPlatforms) { pf in
                        platformAccountCard(pf, spec: spec)
                    }
                }
            }

            DisclosureGroup("高级扩展与跨端同步", isExpanded: $showAdvanced) {
                PlatformsAdvancedView(
                    plugins: $plugins,
                    bridgeOnline: $bridgeOnline,
                    bridgeInput: $bridgeInput,
                    spec: spec,
                    onRefresh: onRefresh,
                    onReloadPlatforms: { await reloadPlatforms() }
                )
                .padding(.top, 10)
            }
            .foregroundColor(spec.secondaryInk)
        }
    }

    private func mobileHubCard(spec: CodaLiquidGlassSpec) -> some View {
        let primaryAcc = authPlatforms.first(where: { $0.loggedIn })
        let loggedInList = authPlatforms.filter { $0.loggedIn }
        return Button(action: {
            withAnimation(.spring(response: 0.32, dampingFraction: 0.84)) { activeSubpage = .platforms }
        }) {
            HStack(spacing: 13) {
                UserAvatarCircleView(
                    avatarUrl: primaryAcc?.avatarUrl,
                    fallbackText: primaryAcc?.nickname ?? "",
                    size: 52,
                    chipBg: spec.cardBg,
                    inkColor: spec.primaryInk
                )
                VStack(alignment: .leading, spacing: 4) {
                    Text(primaryAcc?.nickname.isEmpty == false ? (primaryAcc?.nickname ?? "") : "点击登录账号")
                        .font(.system(size: 19, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                        .lineLimit(1)
                    if !loggedInList.isEmpty {
                        HStack(spacing: 6) {
                            ForEach(Array(loggedInList.prefix(4))) { pf in
                                PlatformLogoView(
                                    sourceId: pf.sourceId,
                                    name: pf.name,
                                    iconUrl: pf.iconUrl,
                                    brandColorHex: pf.brandColor,
                                    glyph: pf.glyph,
                                    size: 16,
                                    radius: 4
                                )
                            }
                            Text("\(loggedInList.count) 个账号已连接")
                                .font(.caption)
                                .foregroundColor(spec.secondaryInk)
                                .lineLimit(1)
                        }
                    } else {
                        Text(authPlatforms.isEmpty ? "点击右上角添加音乐平台" : "登录账号同步云端歌单")
                            .font(.caption)
                            .foregroundColor(spec.secondaryInk)
                            .lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(spec.secondaryInk)
            }
            .padding(.vertical, 4)
        }
        .buttonStyle(.plain)
    }

    private func platformAccountCard(_ pf: PlatformAccountSummary, spec: CodaLiquidGlassSpec) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                PlatformLogoView(
                    sourceId: pf.sourceId,
                    name: pf.name,
                    iconUrl: pf.iconUrl,
                    brandColorHex: pf.brandColor,
                    glyph: pf.glyph,
                    size: 38,
                    radius: 10
                )

                VStack(alignment: .leading, spacing: 2) {
                    Text(pf.name).font(.subheadline.weight(.bold)).foregroundColor(spec.primaryInk)
                    Text(
                        pf.loggedIn
                            ? "已登录：\(pf.nickname.isEmpty ? "已认证听友" : pf.nickname)\(pf.membershipLabel.isEmpty ? "" : " · \(pf.membershipLabel)")"
                            : "本地沙盒已就绪 · 无需登录即可浏览搜索，或登录同步歌单"
                    )
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
                }

                Spacer(minLength: 0)

                if pf.loggedIn {
                    UserAvatarCircleView(
                        avatarUrl: pf.avatarUrl,
                        fallbackText: pf.nickname.isEmpty ? pf.shortName : pf.nickname,
                        size: 34,
                        chipBg: spec.chipBg,
                        inkColor: spec.primaryInk
                    )
                    .overlay(Circle().strokeBorder(spec.hairline, lineWidth: 0.7))
                }
            }

            HStack(spacing: 8) {
                if pf.supported && !pf.loggedIn {
                    Button(action: { loginPlatform = pf }) {
                        Text(loginButtonTitle(for: pf))
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(spec.accentColor, in: Capsule())
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                if pf.loggedIn && pf.hasLibrary {
                    Button(action: {
                        Task {
                            let liked = await audio.bridge.fetchSourceLibraryLikedSongs(sourceId: pf.sourceId)
                            await MainActor.run {
                                let added = audio.mergeFavorites(liked)
                                audio.statusText = "已同步「\(pf.name)」喜欢曲目 \(added) 首"
                                audio.showToast("已同步「\(pf.name)」喜欢曲目 \(added) 首")
                            }
                        }
                    }) {
                        Text("同步喜欢")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                if pf.loggedIn {
                    Button(action: {
                        Task {
                            await audio.bridge.logoutAuth(sourceId: pf.sourceId)
                            await reloadPlatforms()
                            await onRefresh()
                        }
                    }) {
                        Text("退出登录")
                            .font(.caption)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                Spacer(minLength: 0)
                Button(action: { Task { await uninstallSingle(pf.pluginId, name: pf.name) } }) {
                    Text("卸载")
                        .font(.caption)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .background(spec.chipBg, in: Capsule())
                        .foregroundColor(spec.secondaryInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }
        }
        .padding(14)
        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
        .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.7))
    }

    private func loginButtonTitle(for pf: PlatformAccountSummary) -> String {
        if let custom = pf.loginButtonLabel, !custom.isEmpty { return custom }
        if pf.supportsWebLogin && !pf.supportsQr { return pf.webLoginTitle ?? "官方网页登录" }
        if pf.supportsQr && (pf.supportsSms || pf.supportsPassword) { return "扫码 / 手机号 / 密码" }
        if pf.supportsQr { return "扫码 / 快捷登录" }
        return "凭据登录"
    }

    private func requestDownloadSingle(_ item: PluginRepoEntry) {
        if disclaimerAccepted {
            Task { await downloadSingle(item) }
        } else {
            pendingDownloadAll = false
            pendingDownloadItem = item
            showDisclaimerAlert = true
        }
    }

    private func requestDownloadAll() {
        if disclaimerAccepted {
            Task { await downloadAllPending() }
        } else {
            pendingDownloadItem = nil
            pendingDownloadAll = true
            showDisclaimerAlert = true
        }
    }

    private func syncHubCatalog() async {
        let target = hubUrlInput.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !target.isEmpty else { return }
        hubBusy = true
        hubErrorMsg = ""
        defer { hubBusy = false }
        if let res = await audio.bridge.setBootstrapConfig(repoUrl: target) {
            catalogName = res.catalogName
            discoveryMode = res.discoveryMode
            disclaimerAccepted = res.disclaimerAccepted
            repoEntries = res.items
            if !res.repoUrl.isEmpty { hubUrlInput = res.repoUrl }
            audio.showToast("已切换「\(res.catalogName)」共 \(res.items.count) 个扩展")
        } else {
            hubErrorMsg = "无法连接自定义扩展源，请确认地址可访问且返回有效 catalog.json"
        }
    }

    private func resetCommunityDiscovery() async {
        hubBusy = true
        hubErrorMsg = ""
        defer { hubBusy = false }
        if let res = await audio.bridge.setBootstrapConfig(repoUrl: "", reset: true) {
            catalogName = res.catalogName
            discoveryMode = res.discoveryMode
            disclaimerAccepted = res.disclaimerAccepted
            repoEntries = res.items
            hubUrlInput = ""
            audio.showToast("已恢复社区自动发现，发现 \(res.items.count) 个扩展")
        }
    }

    private func downloadSingle(_ item: PluginRepoEntry) async {
        downloadingIds.insert(item.id)
        hubErrorMsg = ""
        defer { downloadingIds.remove(item.id) }
        let ok = await audio.bridge.connectBootstrapPlatforms(ids: [item.id], force: item.updateAvailable, acceptDisclaimer: true)
        if ok > 0 {
            audio.showToast("已下载并加载「\(item.name)」")
            await reloadPlatforms()
            await onRefresh()
        } else {
            hubErrorMsg = "下载「\(item.name)」失败，请检查网络连接或稍后重试"
        }
    }

    private func downloadAllPending() async {
        let targets = repoEntries.filter { !$0.installed || $0.updateAvailable }.map(\.id)
        guard !targets.isEmpty else { return }
        hubBusy = true
        hubErrorMsg = ""
        defer { hubBusy = false }
        let ok = await audio.bridge.connectBootstrapPlatforms(ids: targets, force: true, acceptDisclaimer: true)
        audio.showToast("已下载并启用 \(ok) 个平台插件")
        await reloadPlatforms()
        await onRefresh()
    }

    private func uninstallSingle(_ pluginId: String, name: String) async {
        if await audio.bridge.uninstallPlugin(pluginId) {
            audio.showToast("已卸载「\(name)」")
            await reloadPlatforms()
            await onRefresh()
        }
    }

    private func reloadPlatforms(forceRefresh: Bool = false) async {
        if ShowcaseLaunchOptions.isDemoShowcase {
            await MainActor.run { if authPlatforms.isEmpty { authPlatforms = ShowcaseSeed.demoPlatforms() } }
            return
        }
        let items = await audio.bridge.fetchAuthSummary()
        let boot = await audio.bridge.fetchBootstrap(refresh: forceRefresh)
        await MainActor.run {
            authPlatforms = items
            discoveryMode = boot.discoveryMode
            disclaimerAccepted = boot.disclaimerAccepted
            if !boot.repoUrl.isEmpty { hubUrlInput = boot.repoUrl }
            else if boot.discoveryMode == "community" { hubUrlInput = "" }
            if !boot.catalogName.isEmpty { catalogName = boot.catalogName }
            repoEntries = boot.items
        }
    }
}
