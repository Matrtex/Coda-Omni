// Apple 全端平台高级配置子视图：自托管 Bridge、跨端同步、直链 .codaplugin / 洛雪脚本导入、沙盒自检与已加载插件列表。

import SwiftUI

struct PlatformsAdvancedView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var plugins: [PluginSummaryModel]
    @Binding var bridgeOnline: Bool
    @Binding var bridgeInput: String
    let spec: CodaLiquidGlassSpec
    let onRefresh: () async -> Void
    let onReloadPlatforms: () async -> Void

    @State private var lxScriptInput = ""
    @State private var pluginUrlInput = ""
    @State private var sandboxCheckResult = "尚未执行本机沙盒测试"

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            bridgeAndSyncSections
            pluginInstallSection
            sandboxSelfTestSection
            loadedPluginsList
        }
    }

    private var bridgeAndSyncSections: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 10) {
                Text("自托管 Coda-Omni Bridge 地址（可选）")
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
                        Task {
                            await onRefresh()
                            await onReloadPlatforms()
                        }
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
                Text(bridgeOnline ? "当前状态：Bridge 在线（已加载 \(plugins.count) 个插件）" : "当前模式：本机 JavaScriptCore 独立沙盒（已下载 \(plugins.count) 个插件）")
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
        }
    }

    private var pluginInstallSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("手动安装 .codaplugin 直链或洛雪音源脚本")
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
                            await onReloadPlatforms()
                            await onRefresh()
                            audio.showToast("已下载并加载插件")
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
                TextField("粘贴洛雪 globalThis.lx JS 源码（需连接 Bridge）", text: $lxScriptInput)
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
    }

    private var sandboxSelfTestSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("本机 JavaScriptCore 沙盒自检")
                .font(.subheadline.weight(.semibold))
                .foregroundColor(spec.primaryInk)
            Text(sandboxCheckResult).font(.caption).foregroundColor(spec.secondaryInk)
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
    }

    @ViewBuilder
    private var loadedPluginsList: some View {
        Text("已下载插件（\(plugins.count)）")
            .font(.headline)
            .foregroundColor(spec.primaryInk)

        if plugins.isEmpty {
            Text("当前未下载任何平台插件，请在上方「音乐平台插件中心」按需点击下载，或直接粘贴 .codaplugin 直链安装。")
                .font(.caption)
                .foregroundColor(spec.secondaryInk)
        } else {
            ForEach(plugins) { plugin in
                HStack(spacing: 8) {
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
                        let nextMode = plugin.mode == "enabled" ? "disabled" : "enabled"
                        Task {
                            if await audio.bridge.setPluginMode(pluginId: plugin.id, mode: nextMode) {
                                await onReloadPlatforms()
                                await onRefresh()
                            }
                        }
                    }) {
                        Text(plugin.mode == "enabled" ? "停用" : "启用")
                            .font(.caption)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())

                    Button(action: {
                        Task {
                            if await audio.bridge.uninstallPlugin(plugin.id) {
                                await onReloadPlatforms()
                                await onRefresh()
                            }
                        }
                    }) {
                        Text("卸载")
                            .font(.caption)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.secondaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                .padding(14)
                .background(spec.cardBg, in: IosSquircleShape(radius: 12))
                .overlay(IosSquircleShape(radius: 12).strokeBorder(spec.hairline, lineWidth: 0.7))
            }
        }
    }

    private func runLocalSandboxSelfTest() {
        #if canImport(JavaScriptCore)
        let manifest = PluginManifestModel(coda: 1, id: "self-check-demo", version: "1.0.0", main: "index.js", hosts: ["api.example.com"])
        let script = """
        module.exports = {
            activate: function(host) {
                var digest = host.crypto.sha256('coda-omni');
                host.storage.set('boot', digest);
                host.sources.register({
                    id: 'self-check-source',
                    capabilities: {
                        'search@1': {
                            searchSongs: function(kw) { return { items: [{ id: 's1', title: '自检曲目 - ' + kw }] }; }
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
