// Apple 全端插件中心与跨端同步视图：Bridge 网关设置、插件模式切换、URL/洛雪安装、本机沙盒测试与跨端快照同步。

import SwiftUI

struct PlatformsView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var plugins: [PluginSummaryModel]
    @Binding var bridgeOnline: Bool
    @Binding var bridgeInput: String
    let pagePadding: CGFloat
    let onRefresh: () async -> Void

    @State private var lxScriptInput = ""
    @State private var pluginUrlInput = ""
    @State private var repoUrlInput = ""
    @State private var catalogName = "云端音乐平台"
    @State private var repoEntries: [PluginRepoEntry] = []
    @State private var selectedRepoIds: Set<String> = []
    @State private var platforms: [PlatformAccountSummary] = []
    @State private var loginPlatform: PlatformAccountSummary?
    @State private var showAdvanced = false
    @State private var sandboxCheckResult = "尚未执行本机沙盒测试"

    private let accentColor = Color(red: 0.988, green: 0.235, blue: 0.267)
    private var primaryInk: Color { colorScheme == .light ? Color(red: 0.09, green: 0.10, blue: 0.14) : .white }
    private var secondaryInk: Color { colorScheme == .light ? Color(red: 0.36, green: 0.39, blue: 0.46) : .white.opacity(0.68) }
    private var cardBg: Color { colorScheme == .light ? Color.white.opacity(0.86) : Color.white.opacity(0.06) }
    private var chipBg: Color { colorScheme == .light ? Color.black.opacity(0.07) : Color.white.opacity(0.14) }
    private var inputBg: Color { colorScheme == .light ? Color.black.opacity(0.05) : Color.white.opacity(0.1) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("平台与账号中心")
                    .font(.title2.bold())
                    .foregroundColor(primaryInk)

                if !platforms.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("已接入平台与账号（\(platforms.count)）")
                            .font(.headline)
                            .foregroundColor(primaryInk)
                        ForEach(platforms) { pf in
                            VStack(alignment: .leading, spacing: 8) {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(pf.name)
                                            .font(.subheadline.weight(.bold))
                                            .foregroundColor(primaryInk)
                                        Text(pf.loggedIn
                                             ? "已登录：\(pf.nickname.isEmpty ? "已认证听友" : pf.nickname)\(pf.membershipLabel.isEmpty ? "" : " · \(pf.membershipLabel)")"
                                             : "访客音源已就绪 · 无需登录即可浏览搜索，或登录同步歌单")
                                            .font(.caption)
                                            .foregroundColor(secondaryInk)
                                    }
                                    Spacer()
                                }
                                HStack(spacing: 8) {
                                    if pf.supported && !pf.loggedIn {
                                        Button(pf.supportsQr ? "扫码 / 账号登录" : "登录账号") {
                                            loginPlatform = pf
                                        }
                                        .buttonStyle(.plain)
                                        .font(.caption.weight(.semibold))
                                        .padding(.horizontal, 12)
                                        .padding(.vertical, 7)
                                        .background(accentColor, in: Capsule())
                                        .foregroundColor(.white)
                                    }
                                    if pf.loggedIn && pf.hasLibrary {
                                        Button("同步喜欢") {
                                            Task {
                                                let liked = await audio.bridge.fetchSourceLibraryLikedSongs(sourceId: pf.sourceId)
                                                await MainActor.run {
                                                    let added = audio.mergeFavorites(liked)
                                                    audio.statusText = "已同步「\(pf.name)」喜欢曲目 \(added) 首"
                                                }
                                            }
                                        }
                                        .buttonStyle(.plain)
                                        .font(.caption.weight(.semibold))
                                        .padding(.horizontal, 12)
                                        .padding(.vertical, 7)
                                        .background(chipBg, in: Capsule())
                                        .foregroundColor(primaryInk)
                                    }
                                    if pf.loggedIn {
                                        Button("退出登录") {
                                            Task {
                                                await audio.bridge.logoutAuth(sourceId: pf.sourceId)
                                                await reloadPlatforms()
                                            }
                                        }
                                        .buttonStyle(.plain)
                                        .font(.caption)
                                        .padding(.horizontal, 12)
                                        .padding(.vertical, 7)
                                        .background(chipBg, in: Capsule())
                                        .foregroundColor(primaryInk)
                                    }
                                }
                            }
                            .padding(14)
                            .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                        }
                    }
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text(repoEntries.isEmpty ? "绑定云端音乐平台目录" : "可接入的音乐平台 · \(catalogName)")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(primaryInk)
                    if repoEntries.isEmpty {
                        HStack(spacing: 8) {
                            TextField("输入默认云端平台目录地址（绑定一次自动热更新）", text: $repoUrlInput)
                                .textFieldStyle(.plain)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background(inputBg, in: RoundedRectangle(cornerRadius: 10))
                                .foregroundColor(primaryInk)
                            Button("获取列表") {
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
                                        }
                                    }
                                }
                            }
                            .buttonStyle(.plain)
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(accentColor, in: RoundedRectangle(cornerRadius: 10))
                            .foregroundColor(.white)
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
                                        .foregroundColor(item.installed ? .green : (selectedRepoIds.contains(item.id) ? accentColor : secondaryInk))
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(item.name)
                                            .font(.subheadline.weight(.medium))
                                            .foregroundColor(primaryInk)
                                        Text(item.installed ? "已接入 · 访客音源就绪" : item.description)
                                            .font(.caption2)
                                            .foregroundColor(secondaryInk)
                                    }
                                    Spacer()
                                }
                            }
                            .buttonStyle(.plain)
                        }
                        Button("开始听歌（接入所选 \(selectedRepoIds.count) 个平台）") {
                            Task {
                                let cnt = await audio.bridge.connectBootstrapPlatforms(ids: Array(selectedRepoIds))
                                await onRefresh()
                                await reloadPlatforms()
                                await MainActor.run { audio.statusText = "已接入 \(cnt) 个音乐平台，访客音源已就绪" }
                            }
                        }
                        .buttonStyle(.plain)
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(accentColor, in: Capsule())
                        .foregroundColor(.white)
                    }
                }
                .padding(16)
                .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                DisclosureGroup("高级扩展与手动配置", isExpanded: $showAdvanced) {
                VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 10) {
                    Text("自托管 Coda-Omni Bridge 地址")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(primaryInk)
                    HStack(spacing: 10) {
                        TextField("http://127.0.0.1:4318", text: $bridgeInput)
                            .textFieldStyle(.plain)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 9)
                            .background(inputBg, in: RoundedRectangle(cornerRadius: 10))
                            .foregroundColor(primaryInk)

                        Button(action: {
                            audio.bridge.baseUrl = bridgeInput
                            Task { await onRefresh() }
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
                        .foregroundColor(secondaryInk)
                }
                .padding(16)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                VStack(alignment: .leading, spacing: 10) {
                    Text("开放跨端同步（替代 iCloud）")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(primaryInk)
                    Text("将 Apple 端我喜欢的音乐推送至 Bridge，或拉取 Web / Windows / Linux / Android 的收藏快照合并。")
                        .font(.caption)
                        .foregroundColor(secondaryInk)
                    HStack(spacing: 10) {
                        Button(action: { Task { _ = await audio.pushCloudSync() } }) {
                            Label("推送我喜欢 (\(audio.favorites.count))", systemImage: "icloud.and.arrow.up")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background(accentColor, in: Capsule())
                                .foregroundColor(.white)
                        }
                        .buttonStyle(.plain)

                        Button(action: { Task { _ = await audio.pullCloudSync() } }) {
                            Label("拉取跨端快照", systemImage: "icloud.and.arrow.down")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background(chipBg, in: Capsule())
                                .foregroundColor(primaryInk)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(16)
                .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                VStack(alignment: .leading, spacing: 10) {
                    Text("安装外部 .codaplugin URL 或洛雪音源脚本")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(primaryInk)
                    HStack(spacing: 8) {
                        TextField("输入 .codaplugin 下载直链", text: $pluginUrlInput)
                            .textFieldStyle(.plain)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(inputBg, in: RoundedRectangle(cornerRadius: 10))
                            .foregroundColor(primaryInk)
                        Button("安装") {
                            let target = pluginUrlInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !target.isEmpty else { return }
                            Task {
                                if await audio.bridge.installPluginFromUrl(target) {
                                    pluginUrlInput = ""
                                    await onRefresh()
                                }
                            }
                        }
                        .buttonStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(chipBg, in: RoundedRectangle(cornerRadius: 10))
                        .foregroundColor(primaryInk)
                    }

                    HStack(spacing: 8) {
                        TextField("粘贴洛雪 globalThis.lx JS 源码", text: $lxScriptInput)
                            .textFieldStyle(.plain)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(inputBg, in: RoundedRectangle(cornerRadius: 10))
                            .foregroundColor(primaryInk)
                        Button("导入 LX") {
                            let code = lxScriptInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !code.isEmpty else { return }
                            Task {
                                if await audio.bridge.installLxScript(code: code) {
                                    lxScriptInput = ""
                                    audio.statusText = "已导入洛雪自定义音源"
                                }
                            }
                        }
                        .buttonStyle(.plain)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        .background(chipBg, in: RoundedRectangle(cornerRadius: 10))
                        .foregroundColor(primaryInk)
                    }
                }
                .padding(16)
                .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                VStack(alignment: .leading, spacing: 10) {
                    Text("本机 JavaScriptCore 沙盒自检")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(primaryInk)
                    Text(sandboxCheckResult)
                        .font(.caption)
                        .foregroundColor(secondaryInk)
                    Button(action: runLocalSandboxSelfTest) {
                        Label("验证 .codaplugin 原生能力执行", systemImage: "checkmark.shield")
                            .font(.caption.weight(.semibold))
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .background(chipBg, in: Capsule())
                            .foregroundColor(primaryInk)
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
                .background(cardBg, in: RoundedRectangle(cornerRadius: 16, style: .continuous))

                Text("已加载插件（\(plugins.count)）")
                    .font(.headline)
                    .foregroundColor(primaryInk)

                if plugins.isEmpty {
                    Text("纯净宿主不内置或发布第三方商业平台插件。请在 Bridge 中手动导入外部 .codaplugin 或洛雪音源脚本。")
                        .font(.caption)
                        .foregroundColor(secondaryInk)
                } else {
                    ForEach(plugins) { plugin in
                        HStack {
                            VStack(alignment: .leading, spacing: 3) {
                                Text("\(plugin.name) v\(plugin.version)")
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundColor(primaryInk)
                                Text("模式：\(plugin.mode) · \(plugin.active ? "运行中" : "已停用")")
                                    .font(.caption)
                                    .foregroundColor(secondaryInk)
                            }
                            Spacer()
                            Button(plugin.mode == "enabled" ? "仅换源" : "全部启用") {
                                let nextMode = plugin.mode == "enabled" ? "match-only" : "enabled"
                                Task {
                                    if await audio.bridge.setPluginMode(pluginId: plugin.id, mode: nextMode) {
                                        await onRefresh()
                                    }
                                }
                            }
                            .buttonStyle(.plain)
                            .font(.caption)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(chipBg, in: Capsule())
                            .foregroundColor(primaryInk)
                        }
                        .padding(14)
                        .background(cardBg, in: RoundedRectangle(cornerRadius: 12))
                    }
                }
                }
                .padding(.top, 10)
                }
                .foregroundColor(primaryInk)
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
        .onAppear { Task { await reloadPlatforms() } }
        .onChange(of: plugins.count) { _ in Task { await reloadPlatforms() } }
        .sheet(item: $loginPlatform) { pf in
            PlatformAuthSheetView(bridge: audio.bridge, platform: pf) { nick in
                audio.statusText = "已登录「\(pf.name)」（\(nick)）"
                Task {
                    await reloadPlatforms()
                    await onRefresh()
                }
            }
        }
    }

    private func reloadPlatforms() async {
        let items = await audio.bridge.fetchAuthSummary()
        let boot = await audio.bridge.fetchBootstrap()
        await MainActor.run {
            platforms = items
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
