// Apple 全端设置与关于页面：提供版本号、GitHub 直连更新检测、系统媒体播放器识别状态与配置刷新。

import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let bridge: BridgeClient
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onRefreshBridge: () async -> Void

    @State private var updateStatus = "当前版本 v0.1.4 · 点击「检查更新」通过官方发行通道检测最新版本"
    @State private var latestVersion = "v0.1.4"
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
                            Text("Apple 原生 SwiftUI 架构 · 本机 JavaScriptCore 插件沙盒 · 零 WebView · PolyForm Noncommercial 1.0.0")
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
                            Text("刷新声源状态")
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

                VStack(alignment: .leading, spacing: 10) {
                    Text("系统音乐播放器识别与音频输出")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(spec.primaryInk)
                    Text("当前音频路由：\(audio.audioOutputDeviceName)")
                        .font(.caption.weight(.medium))
                        .foregroundColor(spec.primaryInk)
                    Text("已注册 AVAudioSession (.playback / .longFormAudio)、MPNowPlayingInfoCenter 锁屏与灵动岛媒体卡片、MPRemoteCommandCenter 耳机/CarPlay 线控，以及系统音频文件关联（public.audio / MP3 / FLAC / M4A）。")
                        .font(.caption)
                        .foregroundColor(spec.secondaryInk)
                    Text(bridge.remoteBridgeOnline ? "运行引擎：可选 Bridge 协同模式" : "运行引擎：本机 JavaScriptCore 纯插件沙盒模式（零内置商业平台）")
                        .font(.caption)
                        .foregroundColor(spec.secondaryInk)
                }
                .padding(18)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(spec.cardBg, in: IosSquircleShape(radius: 18))
                .overlay(
                    IosSquircleShape(radius: 18)
                        .strokeBorder(spec.hairline, lineWidth: 0.7)
                )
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
        if let info = await bridge.checkAppUpdate(currentVersion: "0.1.4", platform: currentPlatformKey) {
            latestVersion = "v\(info.latestVersion)"
            hasUpdate = info.hasUpdate
            releaseUrl = info.assetUrl.isEmpty ? info.releaseUrl : info.assetUrl
            updateStatus = info.message
        } else {
            updateStatus = "暂时无法连接 GitHub 发行通道，可稍后重试或点击「发行页面」查看最新版本。"
        }
    }

    private func performHotRefresh() async {
        if bridge.remoteBridgeOnline, let url = URL(string: "\(bridge.baseUrl)/api/update/hot-refresh") {
            var req = URLRequest(url: url)
            req.httpMethod = "POST"
            if let (data, _) = try? await URLSession.shared.data(for: req),
               let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               let msg = obj["message"] as? String {
                updateStatus = msg
            } else {
                updateStatus = "已完成配置与声源规则热刷新"
            }
        } else {
            updateStatus = "已刷新本机已下载平台插件的推荐与登录态"
        }
        await onRefreshBridge()
    }
}
