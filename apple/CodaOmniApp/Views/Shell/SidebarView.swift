// Apple 宽屏（macOS / iPadOS）液态玻璃分组导航侧边栏视图。

import SwiftUI

struct SidebarView: View {
    @Binding var selectedTab: Int
    let bridgeOnline: Bool
    let pluginCount: Int
    let accentColor: Color
    let primaryInk: Color
    let secondaryInk: Color
    let chipBg: Color
    let onImportLocal: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                CodaBrandMarkView()

                VStack(alignment: .leading, spacing: 2) {
                    Text("Coda-Omni")
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(primaryInk)
                    HStack(spacing: 4) {
                        Circle()
                            .fill(bridgeOnline ? Color.green : Color.gray.opacity(0.6))
                            .frame(width: 6, height: 6)
                        Text(bridgeOnline ? "桥接在线 · \(pluginCount) 插件" : "纯本地离线")
                            .font(.system(size: 11))
                            .foregroundColor(secondaryInk)
                    }
                }
                Spacer()
            }
            .padding(.horizontal, 8)
            .padding(.bottom, 10)

            Button(action: { selectedTab = 1 }) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundColor(secondaryInk)
                    Text("搜索")
                        .font(.system(size: 13))
                        .foregroundColor(secondaryInk)
                    Spacer()
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .codaLiquidGlass(in: Capsule(), interactive: true)
            }
            .buttonStyle(.plain)
            .padding(.bottom, 12)

            navItem(title: "主页", icon: "house.fill", tag: 0)
            navItem(title: "3D 封面流", icon: "square.stack.3d.forward.dottedline", tag: 2)

            sidebarGroupHeader("资料库")
                .padding(.top, 12)
            navItem(title: "音乐库与报告", icon: "heart.fill", tag: 3)

            sidebarGroupHeader("平台与扩展")
                .padding(.top, 12)
            navItem(title: "平台与账号", icon: "person.crop.circle.badge.checkmark", tag: 4)

            Spacer()

            Button(action: onImportLocal) {
                Label("导入本地音频", systemImage: "plus.circle.fill")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundColor(primaryInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 9)
                    .codaLiquidGlass(in: Capsule(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 16)
        .frame(width: 230)
        .codaLiquidGlass(in: RoundedRectangle(cornerRadius: 18, style: .continuous), interactive: false)
    }

    private func sidebarGroupHeader(_ title: String) -> some View {
        Text(title)
            .font(.system(size: 12, weight: .bold))
            .foregroundColor(primaryInk.opacity(0.88))
            .padding(.horizontal, 10)
            .padding(.bottom, 2)
    }

    private func navItem(title: String, icon: String, tag: Int) -> some View {
        let selected = selectedTab == tag
        return Button(action: { selectedTab = tag }) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundColor(accentColor)
                    .frame(width: 20)
                Text(title)
                    .font(.system(size: 13.5, weight: selected ? .semibold : .medium))
                    .foregroundColor(primaryInk)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background(
                selected ? chipBg : Color.clear,
                in: RoundedRectangle(cornerRadius: 9, style: .continuous)
            )
        }
        .buttonStyle(.plain)
    }
}
