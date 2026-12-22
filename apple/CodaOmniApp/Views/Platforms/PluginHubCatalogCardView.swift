// Apple 全端社区扩展按需下载卡片视图：开放标签自动发现、首次免责确认、按需点击下载与折叠自定义源。

import SwiftUI

struct PluginHubCatalogCardView: View {
    let catalogName: String
    let discoveryMode: String
    let repoEntries: [PluginRepoEntry]
    let hubBusy: Bool
    let downloadingIds: Set<String>
    let hubErrorMsg: String
    @Binding var hubUrlInput: String
    @Binding var showCustomSource: Bool
    let spec: CodaLiquidGlassSpec
    let onRefresh: () -> Void
    let onDownloadAll: () -> Void
    let onDownloadOne: (PluginRepoEntry) -> Void
    let onUninstallOne: (String, String) -> Void
    let onApplyCustomSource: () -> Void
    let onResetDiscovery: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Image(systemName: "arrow.down.app.fill")
                    .font(.system(size: 18))
                    .foregroundColor(spec.accentColor)
                VStack(alignment: .leading, spacing: 2) {
                    Text(repoEntries.isEmpty ? "可下载的音乐平台（社区扩展）" : "可下载的音乐平台 · \(catalogName)")
                        .font(.subheadline.weight(.bold))
                        .foregroundColor(spec.primaryInk)
                    Text(
                        discoveryMode == "custom"
                            ? "当前使用自定义扩展源；点击下方「点击下载」即可安装到本机 JavaScriptCore 沙盒运行。"
                            : "通过开放社区协议自动发现第三方扩展，按需点击下载到本机沙盒运行，零配置即装即用。"
                    )
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
                }
                Spacer(minLength: 4)
                Button(action: onRefresh) {
                    Text(hubBusy ? "刷新中" : "刷新")
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(spec.chipBg, in: Capsule())
                        .foregroundColor(spec.primaryInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
                .disabled(hubBusy)
            }

            if !hubErrorMsg.isEmpty {
                Text(hubErrorMsg)
                    .font(.caption)
                    .foregroundColor(.red)
            }

            if repoEntries.isEmpty {
                Text("正在通过开放社区协议自动发现扩展目录；若暂未加载，请检查网络或代理设置后点击右上角「刷新」，或展开下方自定义源。")
                    .font(.caption)
                    .foregroundColor(spec.secondaryInk)
            } else {
                let pendingCount = repoEntries.filter { !$0.installed || $0.updateAvailable }.count
                if pendingCount > 0 {
                    Button(action: onDownloadAll) {
                        Label("一键下载全部未安装平台（\(pendingCount)）", systemImage: "square.and.arrow.down.on.square.fill")
                            .font(.caption.weight(.semibold))
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 9)
                            .background(spec.accentColor, in: Capsule())
                            .foregroundColor(spec.accentForegroundInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .disabled(hubBusy)
                }

                VStack(spacing: 8) {
                    ForEach(repoEntries) { item in
                        catalogRow(item)
                    }
                }
            }

            DisclosureGroup("高级：自定义扩展源 / 深链", isExpanded: $showCustomSource) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 8) {
                        TextField("可选：自定义 catalog.json 或 codaomni://hub?url=...", text: $hubUrlInput)
                            .textFieldStyle(.plain)
                            .font(.caption)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .background(spec.inputBg, in: IosSquircleShape(radius: 10))
                            .foregroundColor(spec.primaryInk)

                        Button(action: onApplyCustomSource) {
                            Text(hubBusy ? "连接中…" : "应用")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background(spec.accentColor, in: IosSquircleShape(radius: 10))
                                .foregroundColor(spec.accentForegroundInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                        .disabled(hubBusy || hubUrlInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                    if discoveryMode == "custom" {
                        Button(action: onResetDiscovery) {
                            Text("恢复社区自动发现")
                                .font(.caption2.weight(.semibold))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .background(spec.chipBg, in: Capsule())
                                .foregroundColor(spec.primaryInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                        .disabled(hubBusy)
                    }
                }
                .padding(.top, 6)
            }
            .font(.caption)
            .foregroundColor(spec.secondaryInk)
        }
        .padding(16)
        .codaLiquidGlass(in: IosSquircleShape(radius: 18), interactive: false)
    }

    private func catalogRow(_ item: PluginRepoEntry) -> some View {
        let isDownloading = downloadingIds.contains(item.id)
        return HStack(spacing: 10) {
            PlatformLogoView(
                sourceId: item.id,
                name: item.name,
                iconUrl: item.iconUrl,
                brandColorHex: item.brandColor,
                glyph: item.glyph,
                size: 36,
                radius: 9
            )
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(item.name)
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(spec.primaryInk)
                    Text("v\(item.version)")
                        .font(.caption2)
                        .foregroundColor(spec.secondaryInk)
                }
                Text(item.description)
                    .font(.caption2)
                    .foregroundColor(spec.secondaryInk)
                    .lineLimit(2)
            }
            Spacer(minLength: 6)
            if item.installed && !item.updateAvailable {
                HStack(spacing: 6) {
                    Text("已下载")
                        .font(.caption2.weight(.semibold))
                        .foregroundColor(.green)
                    Button(action: { onUninstallOne(item.id, item.name) }) {
                        Text("卸载")
                            .font(.caption2.weight(.semibold))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(spec.chipBg, in: Capsule())
                            .foregroundColor(spec.primaryInk)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .disabled(isDownloading)
                }
            } else {
                Button(action: { onDownloadOne(item) }) {
                    Text(isDownloading ? "下载中…" : (item.updateAvailable ? "更新" : "点击下载"))
                        .font(.caption.weight(.semibold))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(spec.accentColor, in: Capsule())
                        .foregroundColor(spec.accentForegroundInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
                .disabled(isDownloading)
            }
        }
        .padding(11)
        .background(spec.cardBg, in: IosSquircleShape(radius: 13))
        .overlay(IosSquircleShape(radius: 13).strokeBorder(spec.hairline, lineWidth: 0.7))
    }
}
