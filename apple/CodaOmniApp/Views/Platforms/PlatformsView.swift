// Apple 全端平台与账号中心视图：真实登录头像卡片、Bridge 网关设置、插件管理、本机沙盒自检与跨端快照同步。

import SwiftUI

struct PlatformsView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var plugins: [PluginSummaryModel]
    @Binding var bridgeOnline: Bool
    @Binding var bridgeInput: String
    @Binding var authPlatforms: [PlatformAccountSummary]
    let pagePadding: CGFloat
    let isWide: Bool
    let onRefresh: () async -> Void

    @State private var lxScriptInput = ""
    @State private var pluginUrlInput = ""
    @State private var repoUrlInput = ""
    @State private var catalogName = "云端音乐平台"
    @State private var repoEntries: [PluginRepoEntry] = []
    @State private var selectedRepoIds: Set<String> = []
    @State private var loginPlatform: PlatformAccountSummary?
    @State private var showAdvanced = false
    @State private var sandboxCheckResult = "尚未执行本机沙盒测试"

    private var spec: CodaLiquidGlassSpec {
        CodaLiquidGlassSpec.resolved(for: colorScheme)
    }

    var body: some View {
        let currentSpec = spec
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                Text("平台与账号中心")
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(currentSpec.primaryInk)
                    .padding(.trailing, isWide ? 44 : 122)

                if !authPlatforms.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("已接入平台与账号（\(authPlatforms.count)）")
                            .font(.headline)
                            .foregroundColor(currentSpec.primaryInk)
                        ForEach(authPlatforms) { pf in
                            platformAccountCard(pf, spec: currentSpec)
                        }
                    }
                }

                cloudCatalogSection(spec: currentSpec)

                DisclosureGroup("高级扩展与手动配置", isExpanded: $showAdvanced) {
                    advancedConfigSections(spec: currentSpec)
                        .padding(.top, 10)
                }
                .foregroundColor(currentSpec.primaryInk)
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 14)
            .padding(.bottom, 146)
        }
        .onAppear { Task { await reloadPlatforms() } }
        .onChange(of: plugins.count) { _ in Task { await reloadPlatforms() } }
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

    private func platformAccountCard(_ pf: PlatformAccountSummary, spec: CodaLiquidGlassSpec) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                PlatformLogoView(sourceId: pf.sourceId, name: pf.name, size: 38, radius: 10)

                VStack(alignment: .leading, spacing: 2) {
                    Text(pf.name)
                        .font(.subheadline.weight(.bold))
                        .foregroundColor(spec.primaryInk)
                    Text(
                        pf.loggedIn
                            ? "已登录：\(pf.nickname.isEmpty ? "已认证听友" : pf.nickname)\(pf.membershipLabel.isEmpty ? "" : " · \(pf.membershipLabel)")"
                            : "访客音源已就绪 · 无需登录即可浏览搜索，或登录同步歌单"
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
                    .overlay(
                        Circle()
                            .strokeBorder(spec.hairline, lineWidth: 0.7)
                    )
                }
            }

            HStack(spacing: 8) {
                if pf.supported && !pf.loggedIn {
                    Button(action: { loginPlatform = pf }) {
                        Text(pf.supportsWebLogin ? (pf.sourceId == "itunes" ? "Apple 官方登录" : "官方页面登录") : (pf.supportsQr ? "扫码 / 账号登录" : "登录账号"))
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
            }
        }
        .padding(14)
        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
        .overlay(
            IosSquircleShape(radius: 16)
                .strokeBorder(spec.hairline, lineWidth: 0.7)
        )
    }

    private func cloudCatalogSection(spec: CodaLiquidGlassSpec) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(repoEntries.isEmpty ? "绑定云端音乐平台目录" : "可接入的音乐平台 · \(catalogName)")
                .font(.subheadline.weight(.semibold))
                .foregroundColor(spec.primaryInk)
            if repoEntries.isEmpty {
                HStack(spacing: 8) {
                    TextField("输入默认云端平台目录地址（绑定一次自动热更新）", text: $repoUrlInput)
                        .textFieldStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(spec.inputBg, in: IosSquircleShape(radius: 10))
                        .foregroundColor(spec.primaryInk)
                    Button(action: {
                        let target = repoUrlInput.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !target.isEmpty else { return }
                        Task {
                            if let res = await audio.bridge.setBootstrapConfig(repoUrl: target) {
                                await MainActor.run {
                                    catalogName = res.catalogName
                                    repoEntries = res.items
                                    selectedRepoIds = Set(res.items.map(\.id))
                                    repoUrlInput = ""
                                    audio.statusText = "已同步「\(res.catalogName)」共 \(res.items.count) 个平台"
                                    audio.showToast("已同步「\(res.catalogName)」共 \(res.items.count) 个平台")
                                }
                            }
                        }
                    }) {
                        Text("获取列表")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.accentColor, in: IosSquircleShape(radius: 10))
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
            } else {
                ForEach(repoEntries) { item in
                    Button(action: {
                        if selectedRepoIds.contains(item.id) {
                            selectedRepoIds.remove(item.id)
                        } else {
                            selectedRepoIds.insert(item.id)
                        }
                    }) {
                        HStack {
                            Image(systemName: (item.installed || selectedRepoIds.contains(item.id)) ? "checkmark.circle.fill" : "circle")
                                .foregroundColor(item.installed ? .green : (selectedRepoIds.contains(item.id) ? spec.accentColor : spec.secondaryInk))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.name)
                                    .font(.subheadline.weight(.medium))
                                    .foregroundColor(spec.primaryInk)
                                Text(item.installed ? "已接入 · 访客音源就绪" : item.description)
                                    .font(.caption2)
                                    .foregroundColor(spec.secondaryInk)
                            }
                            Spacer()
                        }
                    }
                    .buttonStyle(.plain)
                }
                Button(action: {
                    Task {
                        let cnt = await audio.bridge.connectBootstrapPlatforms(ids: Array(selectedRepoIds))
                        await onRefresh()
                        await reloadPlatforms()
                        await MainActor.run {
                            audio.statusText = "已接入 \(cnt) 个音乐平台，访客音源已就绪"
                            audio.showToast("已接入 \(cnt) 个音乐平台")
                        }
                    }
                }) {
                    Text("开始听歌（接入所选 \(selectedRepoIds.count) 个平台）")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(spec.accentColor, in: Capsule())
                        .foregroundColor(spec.accentForegroundInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }
        }
        .padding(16)
        .background(spec.cardBg, in: IosSquircleShape(radius: 16))
        .overlay(
            IosSquircleShape(radius: 16)
                .strokeBorder(spec.hairline, lineWidth: 0.7)
        )
    }

    private func advancedConfigSections(spec: CodaLiquidGlassSpec) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 10) {
                Text("自托管 Coda-Omni Bridge 地址")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.primaryInk)
                HStack(spacing: 10) {
                    TextField("http://127.0.0.1:4318", text: $bridgeInput)
                        .textFieldStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 9)
                        .background(spec.inputBg, in: IosSquircleShape(radius: 10))
                        .foregroundColor(spec.primaryInk)

                    Button(action: {
                        audio.bridge.baseUrl = bridgeInput
                        Task { await onRefresh() }
                    }) {
                        Text("连接")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 14)
                            .padding(.vertical, 9)
                            .background(spec.accentColor, in: IosSquircleShape(radius: 10))
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                Text(bridgeOnline ? "当前状态：Bridge 在线（已加载 \(plugins.count) 个插件）" : "当前状态：Bridge 未连接，已自动使用本机离线模式")
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
            }
            .padding(16)
            .codaLiquidGlass(in: IosSquircleShape(radius: 16), interactive: false)

            VStack(alignment: .leading, spacing: 10) {
                Text("开放跨端同步（替代 iCloud）")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.primaryInk)
                Text("将 Apple 端我喜欢的音乐推送至 Bridge，或拉取 Web / Windows / Linux / Android 的收藏快照合并。")
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
                HStack(spacing: 10) {
                    Button(action: { Task { _ = await audio.pushCloudSync() } }) {
                        Label("推送我喜欢 (\(audio.favorites.count))", systemImage: "icloud.and.arrow.up")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.accentColor, in: Capsule())
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())

                    Button(action: { Task { _ = await audio.pullCloudSync() } }) {
                        Label("拉取跨端快照", systemImage: "icloud.and.arrow.down")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
            }
            .padding(16)
            .background(spec.cardBg, in: IosSquircleShape(radius: 16))
            .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.7))

            VStack(alignment: .leading, spacing: 10) {
                Text("安装外部 .codaplugin URL 或洛雪音源脚本")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.primaryInk)
                HStack(spacing: 8) {
                    TextField("输入 .codaplugin 下载直链", text: $pluginUrlInput)
                        .textFieldStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(spec.inputBg, in: IosSquircleShape(radius: 10))
                        .foregroundColor(spec.primaryInk)
                    Button(action: {
                        let target = pluginUrlInput.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !target.isEmpty else { return }
                        Task {
                            if await audio.bridge.installPluginFromUrl(target) {
                                pluginUrlInput = ""
                                await onRefresh()
                            }
                        }
                    }) {
                        Text("安装")
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.chipBg, in: IosSquircleShape(radius: 10))
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                HStack(spacing: 8) {
                    TextField("粘贴洛雪 globalThis.lx JS 源码", text: $lxScriptInput)
                        .textFieldStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(spec.inputBg, in: IosSquircleShape(radius: 10))
                        .foregroundColor(spec.primaryInk)
                    Button(action: {
                        let code = lxScriptInput.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !code.isEmpty else { return }
                        Task {
                            if await audio.bridge.installLxScript(code: code) {
                                lxScriptInput = ""
                                audio.statusText = "已导入洛雪自定义音源"
                                audio.showToast("已导入洛雪自定义音源")
                            }
                        }
                    }) {
                        Text("导入 LX")
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.chipBg, in: IosSquircleShape(radius: 10))
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
            }
            .padding(16)
            .background(spec.cardBg, in: IosSquircleShape(radius: 16))
            .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.7))

            VStack(alignment: .leading, spacing: 10) {
                Text("本机 JavaScriptCore 沙盒自检")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.primaryInk)
                Text(sandboxCheckResult)
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
                Button(action: runLocalSandboxSelfTest) {
                    Label("验证 .codaplugin 原生能力执行", systemImage: "checkmark.shield")
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(spec.chipBg, in: Capsule())
                        .foregroundColor(spec.primaryInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }
            .padding(16)
            .background(spec.cardBg, in: IosSquircleShape(radius: 16))
            .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.7))

            Text("已加载插件（\(plugins.count)）")
                .font(.headline)
                .foregroundColor(spec.primaryInk)

            if plugins.isEmpty {
                Text("内置主流音乐平台已自动就绪；如需更多自定义数据源，可在此手动导入扩展包或洛雪音源脚本。")
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
            } else {
                ForEach(plugins) { plugin in
                    HStack {
                        VStack(alignment: .leading, spacing: 3) {
                            Text("\(plugin.name) v\(plugin.version)")
                                .font(.subheadline.weight(.semibold))
                                .foregroundColor(spec.primaryInk)
                            Text("模式：\(plugin.mode) · \(plugin.active ? "运行中" : "已停用")")
                                .font(.caption)
                                .foregroundColor(spec.secondaryInk)
                        }
                        Spacer()
                        Button(action: {
                            let nextMode = plugin.mode == "enabled" ? "match-only" : "enabled"
                            Task {
                                if await audio.bridge.setPluginMode(pluginId: plugin.id, mode: nextMode) {
                                    await onRefresh()
                                }
                            }
                        }) {
                            Text(plugin.mode == "enabled" ? "仅换源" : "全部启用")
                                .font(.caption)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .background(spec.chipBg, in: Capsule())
                                .foregroundColor(spec.primaryInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                    .padding(14)
                    .background(spec.cardBg, in: IosSquircleShape(radius: 12))
                    .overlay(IosSquircleShape(radius: 12).strokeBorder(spec.hairline, lineWidth: 0.7))
                }
            }
        }
    }

    private func reloadPlatforms() async {
        if ShowcaseLaunchOptions.isDemoShowcase {
            await MainActor.run {
                if authPlatforms.isEmpty {
                    authPlatforms = ShowcaseSeed.demoPlatforms()
                }
            }
            return
        }
        let items = await audio.bridge.fetchAuthSummary()
        let boot = await audio.bridge.fetchBootstrap()
        await MainActor.run {
            authPlatforms = items
            if !boot.catalogName.isEmpty { catalogName = boot.catalogName }
            if !boot.items.isEmpty {
                repoEntries = boot.items
                if selectedRepoIds.isEmpty {
                    selectedRepoIds = Set(boot.items.map(\.id))
                }
            }
        }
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
                var digest = host.crypto.sha256('coda-omni');
                host.storage.set('boot', digest);
                host.sources.register({
                    id: 'self-check-source',
                    capabilities: {
                        'search@1': {
                            searchSongs: function(kw) {
                                return { items: [{ id: 's1', title: '自检曲目 - ' + kw }] };
                            }
                        }
                    }
                });
            }
        };
        """
        do {
            let runtime = try PluginSandboxRuntime(manifest: manifest, scriptSource: script)
            runtime.activate()
            let songs = runtime.invokeSearchSongs(sourceId: "self-check-source", keyword: "测试")
            let okHost = runtime.isHostAllowed("https://api.example.com/v1") && !runtime.isHostAllowed("http://127.0.0.1:4318")
            sandboxCheckResult = "通过 · 已注册音源 \(runtime.registeredSourceIds.count) 个，执行 searchSongs 返回 \(songs.count) 首，域名与 SSRF 白名单校验 \(okHost ? "正常" : "异常")"
        } catch {
            sandboxCheckResult = "沙盒异常：\(error.localizedDescription)"
        }
        #else
        sandboxCheckResult = "当前系统不支持 JavaScriptCore"
        #endif
    }
}
