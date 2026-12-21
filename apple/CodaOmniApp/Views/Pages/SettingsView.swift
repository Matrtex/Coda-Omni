// Apple 全端设置与关于页面：提供版本号、在线检查更新、安装包通道与零重启配置热更新（对齐单一液态玻璃色板）。

import SwiftUI

struct SettingsView: View {
    let bridge: BridgeClient
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onRefreshBridge: () async -> Void

    @State private var updateStatus = "当前版本 v0.1.0 · 点击「检查更新」检测最新发行版与热更新"
    @State private var latestVersion = "v0.1.0"
    @State private var releaseUrl = "https://github.com/Matrtex/Coda-Omni/releases"
    @State private var hasUpdate = false
    @State private var checking = false

    private var currentPlatformKey: String {
        #if os(macOS)
        return "macos"
        #else
        return "ios"
        #endif
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 20) {
                Text("设置与关于")
                    .font(.system(size: isWide ? 32 : 28, weight: .bold))
                    .foregroundColor(spec.primaryInk)
                    .padding(.trailing, isWide ? 44 : 122)

                VStack(alignment: .leading, spacing: 14) {
                    HStack(spacing: 12) {
                        CodaIconView(kind: .settings, color: spec.accentColor, size: 26, isActive: true)
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 8) {
                                Text("Coda-Omni")
                                    .font(.headline)
                                    .foregroundColor(spec.primaryInk)
                                Text(latestVersion)
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(spec.chipBg, in: Capsule())
                                    .foregroundColor(spec.primaryInk)
                            }
                            Text("Apple 原生 SwiftUI 架构 · 零 WebView 高性能 · PolyForm Noncommercial 1.0.0")
                                .font(.caption)
                                .foregroundColor(spec.secondaryInk)
                        }
                    }

                    Text(updateStatus)
                        .font(.subheadline)
                        .foregroundColor(spec.primaryInk)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(spec.inputBg, in: IosSquircleShape(radius: 12))

                    HStack(spacing: 10) {
                        Button(action: { Task { await performCheckUpdate() } }) {
                            Text(checking ? "检查中…" : "检查更新")
                                .font(.subheadline.weight(.semibold))
                                .foregroundColor(spec.accentForegroundInk)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 9)
                                .background(spec.accentColor, in: Capsule())
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                        .disabled(checking)

                        Button(action: { Task { await performHotRefresh() } }) {
                            Text("热更新配置")
                                .font(.subheadline.weight(.medium))
                                .foregroundColor(spec.primaryInk)
                                .padding(.horizontal, 14)
                                .padding(.vertical, 9)
                                .codaLiquidGlass(in: Capsule(), interactive: true)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())

                        if let url = URL(string: releaseUrl) {
                            Link(hasUpdate ? "下载新安装包" : "发行页面", destination: url)
                                .font(.subheadline.weight(.medium))
                                .foregroundColor(spec.primaryInk)
                                .padding(.horizontal, 10)
                        }
                    }
                }
                .padding(18)
                .codaLiquidGlass(in: IosSquircleShape(radius: 20), interactive: false)
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 14)
            .padding(.bottom, 146)
        }
    }

    private func performCheckUpdate() async {
        checking = true
        updateStatus = "正在连接官方发行通道检查最新版本…"
        defer { checking = false }
        let endpoint = "\(bridge.baseUrl)/api/update/check?platform=\(currentPlatformKey)&currentVersion=0.1.0"
        guard let url = URL(string: endpoint) else { return }
        do {
            let (data, _) = try await URLSession.shared.data(from: url)
            if let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any] {
                latestVersion = "v\(obj["latestVersion"] as? String ?? "0.1.0")"
                hasUpdate = (obj["hasUpdate"] as? Bool) ?? false
                releaseUrl = (obj["assetUrl"] as? String).flatMap { $0.isEmpty ? nil : $0 }
                    ?? (obj["releaseUrl"] as? String)
                    ?? releaseUrl
                updateStatus = (obj["message"] as? String) ?? "当前已是最新版本 v0.1.0"
            }
        } catch {
            updateStatus = "暂时无法连接更新服务，可稍后重试或点击「发行页面」获取最新安装包。"
        }
    }

    private func performHotRefresh() async {
        guard let url = URL(string: "\(bridge.baseUrl)/api/update/hot-refresh") else { return }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        do {
            let (data, _) = try await URLSession.shared.data(for: req)
            if let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
               let msg = obj["message"] as? String {
                updateStatus = msg
            } else {
                updateStatus = "已完成配置与音源规则热刷新"
            }
            await onRefreshBridge()
        } catch {
            updateStatus = "热刷新失败，请确认本地桥接服务已启动。"
        }
    }
}
