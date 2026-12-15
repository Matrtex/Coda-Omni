// Apple 全端插件中心与跨端同步视图：Bridge 网关设置、插件模式切换、URL/洛雪安装、本机沙盒测试与跨端快照同步。

import SwiftUI

struct PluginsAndSyncView: View {
    @Environment(\.colorScheme) private var colorScheme
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var plugins: [PluginSummaryModel]
    @Binding var bridgeOnline: Bool
    @Binding var bridgeInput: String
    let pagePadding: CGFloat
    let onRefresh: () async -> Void

    @State private var lxScriptInput = ""
    @State private var pluginUrlInput = ""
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
                Text("插件中心、同步与设置")
                    .font(.title2.bold())
                    .foregroundColor(primaryInk)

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
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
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
