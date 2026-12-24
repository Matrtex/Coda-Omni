// Apple 全端极简分组列表风格设置与关于页：清爽版本检测、单行音频路由状态与可折叠系统播控说明。

import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let bridge: BridgeClient
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onRefreshBridge: () async -> Void

    @State private var updateStatus = ""
    @State private var latestVersion = "0.1.13"
    @State private var releaseUrl = "https://github.com/Matrtex/Coda-Omni/releases"
    @State private var hasUpdate = false
    @State private var checking = false
    @State private var showEngineNotes = false

    private var currentPlatformKey: String {
        #if os(macOS)
        return "macos"
        #else
        return "ios"
        #endif
    }

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                if isWide {
                    Text("设置与关于")
                        .font(.system(size: 32, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                        .padding(.trailing, 44)
                }

                // 精简品牌标识行
                HStack(spacing: 12) {
                    CodaIconView(kind: .library, color: spec.primaryInk, size: 22, isActive: true)
                        .frame(width: 44, height: 44)
                        .background(spec.cardBg, in: IosSquircleShape(radius: 13))
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 8) {
                            Text("Coda-Omni")
                                .font(.system(size: 18, weight: .bold))
                                .foregroundColor(spec.primaryInk)
                            Text(hasUpdate ? "新版本 v\(latestVersion)" : "v0.1.13")
                                .font(.caption.weight(.semibold))
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                                .padding(.horizontal, 8)
                                .padding(.vertical, 2)
                                .background(hasUpdate ? Color.green.opacity(0.18) : spec.chipBg, in: Capsule())
                                .foregroundColor(hasUpdate ? .green : spec.secondaryInk)
                        }
                        Text(updateStatus.isEmpty ? "跨平台纯净无损音乐播放器" : updateStatus)
                            .font(.caption)
                            .foregroundColor(spec.secondaryInk)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 0)
                }

                // 分组 1：更新与数据
                sectionGroup(title: "更新与数据") {
                    actionRow(
                        label: "检查软件更新",
                        value: checking ? "检查中…" : (hasUpdate ? "v\(latestVersion) 可用" : "v0.1.13"),
                        valueColor: hasUpdate ? .green : spec.secondaryInk
                    ) {
                        Task { await performCheckUpdate() }
                    }

                    if hasUpdate, let url = URL(string: releaseUrl) {
                        Link(destination: url) {
                            Text("前往下载 v\(latestVersion)")
                                .font(.subheadline.weight(.semibold))
                                .foregroundColor(.white)
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                                .background(Color.green, in: IosSquircleShape(radius: 12))
                        }
                        .padding(.horizontal, 14)
                        .padding(.bottom, 12)
                    }

                    rowDivider
                    actionRow(label: "刷新歌单与推荐缓存", value: "立即刷新") {
                        Task { await performHotRefresh() }
                    }
                }

                // 分组 2：播放与音频
                sectionGroup(title: "播放与音频") {
                    infoRow(label: "当前音频输出", value: audio.audioOutputDeviceName)
                    rowDivider
                    infoRow(label: "运行引擎", value: bridge.remoteBridgeOnline ? "Bridge 协同" : "本机沙盒")
                }

                // 分组 3：关于
                sectionGroup(title: "关于") {
                    infoRow(label: "开源许可", value: "PolyForm Noncommercial")
                    rowDivider
                    actionRow(label: "系统播控与架构说明", value: showEngineNotes ? "收起" : "展开") {
                        withAnimation(.easeInOut(duration: 0.2)) { showEngineNotes.toggle() }
                    }
                    if showEngineNotes {
                        Text("原生 SwiftUI + AVAudioSession (.playback / .longFormAudio)、MPNowPlayingInfoCenter 锁屏与灵动岛媒体卡片、MPRemoteCommandCenter 线控与 CarPlay 联动，本机 JavaScriptCore 隔离沙盒运行扩展。")
                            .font(.caption)
                            .foregroundColor(spec.secondaryInk)
                            .padding(.horizontal, 14)
                            .padding(.bottom, 12)
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 8)
            .padding(.bottom, 146)
        }
    }

    private var rowDivider: some View {
        Rectangle()
            .fill(spec.hairline)
            .frame(height: 0.5)
            .padding(.leading, 14)
    }

    private func sectionGroup<Content: View>(title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.caption.weight(.medium))
                .foregroundColor(spec.secondaryInk)
                .padding(.horizontal, 6)
            VStack(spacing: 0, content: content)
                .background(spec.cardBg, in: IosSquircleShape(radius: 16))
                .overlay(IosSquircleShape(radius: 16).strokeBorder(spec.hairline, lineWidth: 0.6))
        }
    }

    private func actionRow(
        label: String,
        value: String,
        valueColor: Color? = nil,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Text(label)
                    .font(.subheadline.weight(.medium))
                    .foregroundColor(spec.primaryInk)
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(value)
                    .font(.caption)
                    .foregroundColor(valueColor ?? spec.secondaryInk)
                    .lineLimit(1)
                Image(systemName: "chevron.right")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(spec.secondaryInk.opacity(0.7))
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 13)
        }
        .buttonStyle(.plain)
    }

    private func infoRow(label: String, value: String) -> some View {
        HStack(spacing: 10) {
            Text(label)
                .font(.subheadline.weight(.medium))
                .foregroundColor(spec.primaryInk)
                .lineLimit(1)
            Spacer(minLength: 8)
            Text(value)
                .font(.caption)
                .foregroundColor(spec.secondaryInk)
                .lineLimit(1)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 13)
    }

    private func performCheckUpdate() async {
        guard !checking else { return }
        checking = true
        updateStatus = "正在检查最新版本…"
        defer { checking = false }
        if let info = await bridge.checkAppUpdate(currentVersion: "0.1.13", platform: currentPlatformKey) {
            latestVersion = info.latestVersion.trimmingCharacters(in: CharacterSet(charactersIn: "vV"))
            hasUpdate = info.hasUpdate
            releaseUrl = info.assetUrl.isEmpty ? info.releaseUrl : info.assetUrl
            updateStatus = info.hasUpdate ? "发现新版本 v\(latestVersion)" : "当前已是最新版本 v0.1.13"
        } else {
            updateStatus = "暂时无法连接更新服务，请稍后重试"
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
                updateStatus = "已刷新推荐与歌单数据"
            }
        } else {
            updateStatus = "已刷新本机平台推荐与歌单"
        }
        await onRefreshBridge()
    }
}
