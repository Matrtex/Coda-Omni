// Apple 宽屏（macOS / iPadOS）通顶侧边栏：官方平台真实 Logo 羽化声源轨道、已同步我的歌单、真实用户头像条与液态玻璃渐隐高亮。

import SwiftUI

struct SidebarView: View {
    @Binding var selectedTab: Int
    @Binding var selectedSourceId: String
    @Binding var searchKeyword: String
    let bridgeOnline: Bool
    let spec: CodaLiquidGlassSpec
    let authPlatforms: [PlatformAccountSummary]
    let userPlaylists: [PlaylistSummaryModel]
    let onSearchSubmit: () -> Void
    let onOpenDiscover: () -> Void
    let onSelectSource: (String) -> Void
    let onOpenPlaylist: (PlaylistSummaryModel) -> Void
    let onImportLocal: () -> Void
    let onToggleTheme: (CGPoint) -> Void

    @State private var collapsedGroupIds: Set<String> = []

    private var groupedUserPlaylists: [PlaylistGroupSection] {
        PlaylistGroupSection.groupByPlatform(userPlaylists)
    }

    private var isMultiPlatformPlaylists: Bool {
        Set(groupedUserPlaylists.map { $0.sourceId }).count > 1
    }

    private var platformLensItems: [HomePlatformLensItem] {
        HomePlatformLensItem.build(from: authPlatforms)
    }

    private var activeAccount: PlatformAccountSummary? {
        if selectedSourceId != "aggregate",
           let exact = authPlatforms.first(where: { $0.sourceId == selectedSourceId && $0.loggedIn }) {
            return exact
        }
        return authPlatforms.first(where: { $0.loggedIn })
    }

    private var accountTitleText: String {
        guard let account = activeAccount else { return "登录音乐账号" }
        return account.nickname.isEmpty ? "已认证听友" : account.nickname
    }

    private var accountSubtitleText: String {
        guard let account = activeAccount else { return "连接平台同步歌单与无损" }
        let suffix = account.membershipLabel.isEmpty ? "已同步" : account.membershipLabel
        return "\(account.shortName) · \(suffix)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                CodaBrandMarkView()

                VStack(alignment: .leading, spacing: 2) {
                    Text("Coda-Omni")
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                    HStack(spacing: 4) {
                        Circle()
                            .fill(Color.green)
                            .frame(width: 6, height: 6)
                        Text(bridgeOnline ? "插件引擎 · Bridge 在线" : (authPlatforms.isEmpty ? "纯净本地模式" : "本地沙盒 · \(authPlatforms.filter(\.enabled).count) 个平台"))
                            .font(.system(size: 11))
                            .foregroundColor(spec.secondaryInk)
                    }
                }
                Spacer()
            }
            .padding(.horizontal, 8)
            .padding(.bottom, 8)

            // Apple Music 风格宽屏唯一全局搜索框（任意页面直接输入回车检索，支持一键清空回归「新发现」）
            HStack(spacing: 8) {
                CodaIconView(kind: .search, color: spec.secondaryInk, size: 15)
                TextField("搜索歌曲、歌手...", text: $searchKeyword)
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundColor(spec.primaryInk)
                    .onSubmit {
                        selectedTab = 1
                        onSearchSubmit()
                    }
                if !searchKeyword.isEmpty {
                    Button(action: { onOpenDiscover() }) {
                        Image(systemName: "xmark.circle.fill")
                            .font(.system(size: 13))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .codaLiquidGlass(in: Capsule(), interactive: true)
            .padding(.bottom, 8)

            // 横向左右羽化渐隐官方平台声源切换轨道（真实官方 PlatformLogoView + 居中弹簧）
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text("音乐声源")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(spec.secondaryInk.opacity(0.75))
                    Spacer()
                    Button("管理") { selectedTab = 4 }
                        .font(.system(size: 10.5))
                        .foregroundColor(spec.secondaryInk.opacity(0.75))
                        .buttonStyle(.plain)
                }
                .padding(.horizontal, 8)

                ScrollViewReader { proxy in
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(platformLensItems, id: \.id) { item in
                                let active = selectedSourceId == item.id
                                Button(action: {
                                    withAnimation(.spring(response: 0.36, dampingFraction: 0.78)) {
                                        onSelectSource(item.id)
                                        selectedTab = 0
                                        proxy.scrollTo(item.id, anchor: .center)
                                    }
                                }) {
                                    HStack(spacing: 5) {
                                        if item.id == "aggregate" {
                                            CodaIconView(
                                                kind: .allPlatforms,
                                                color: active ? spec.primaryInk : spec.secondaryInk,
                                                size: 14,
                                                isActive: active
                                            )
                                        } else {
                                            PlatformLogoView(
                                                sourceId: item.id,
                                                name: item.shortName,
                                                iconUrl: item.iconUrl,
                                                brandColorHex: item.brandColor,
                                                glyph: item.glyph,
                                                size: 20,
                                                radius: 6
                                            )
                                        }
                                        if active {
                                            Text(item.shortName)
                                                .font(.system(size: 12, weight: .semibold))
                                                .foregroundColor(spec.primaryInk)
                                        }
                                    }
                                    .padding(.horizontal, active ? 10 : 7)
                                    .frame(height: 32)
                                    .background {
                                        if active {
                                            IosSquircleShape(radius: 11)
                                                .fill(spec.chipBg)
                                                .overlay(
                                                    IosSquircleShape(radius: 11)
                                                        .strokeBorder(spec.edgeTop.opacity(0.45), lineWidth: spec.edgeLineWidth)
                                                )
                                        }
                                    }
                                    .opacity(active ? 1.0 : 0.78)
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                                .id(item.id)
                            }
                        }
                        .padding(.horizontal, 12)
                    }
                }
                .frame(height: 38)
                .mask(
                    LinearGradient(
                        stops: [
                            .init(color: .clear, location: 0.0),
                            .init(color: .black, location: 0.10),
                            .init(color: .black, location: 0.90),
                            .init(color: .clear, location: 1.0),
                        ],
                        startPoint: .leading,
                        endPoint: .trailing
                    )
                )
            }
            .padding(.bottom, 6)

            navItem(title: "主页", kind: .home, tag: 0)
            navItem(
                title: "新发现",
                kind: .explore,
                tag: 1,
                isSelectedOverride: selectedTab == 1 && searchKeyword.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                customAction: onOpenDiscover
            )
            navItem(title: "3D 封面流", kind: .coverFlow, tag: 2)

            sidebarGroupHeader("资料库")
                .padding(.top, 10)
            navItem(title: "我喜欢的音乐", kind: .liked, tag: 3)

            sidebarGroupHeader("我的歌单")
                .padding(.top, 12)

            if !userPlaylists.isEmpty {
                ScrollView(showsIndicators: false) {
                    LazyVStack(alignment: .leading, spacing: 6) {
                        ForEach(groupedUserPlaylists) { group in
                            let collapsed = collapsedGroupIds.contains(group.id)
                            VStack(alignment: .leading, spacing: 3) {
                                Button(action: {
                                    withAnimation(.spring(response: 0.28, dampingFraction: 0.82)) {
                                        if collapsed {
                                            collapsedGroupIds.remove(group.id)
                                        } else {
                                            collapsedGroupIds.insert(group.id)
                                        }
                                    }
                                }) {
                                    HStack(spacing: 6) {
                                        let matchedPf = authPlatforms.first(where: { $0.sourceId == group.sourceId })
                                        PlatformLogoView(
                                            sourceId: group.sourceId,
                                            name: group.sourceName,
                                            iconUrl: matchedPf?.iconUrl,
                                            brandColorHex: matchedPf?.brandColor,
                                            glyph: matchedPf?.glyph,
                                            size: 15,
                                            radius: 4
                                        )
                                        Text(group.chipLabel(multiPlatform: isMultiPlatformPlaylists))
                                            .font(.system(size: 11.5, weight: .semibold))
                                            .foregroundColor(spec.secondaryInk)
                                            .lineLimit(1)
                                        Text("\(group.playlists.count)")
                                            .font(.system(size: 10, weight: .medium).monospacedDigit())
                                            .foregroundColor(spec.secondaryInk.opacity(0.72))
                                        Spacer(minLength: 0)
                                        Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                                            .font(.system(size: 9.5, weight: .semibold))
                                            .foregroundColor(spec.secondaryInk.opacity(0.68))
                                    }
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 4)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)

                                if !collapsed {
                                    ForEach(group.playlists, id: \.playlistKey) { playlist in
                                        Button(action: { onOpenPlaylist(playlist) }) {
                                            HStack(spacing: 9) {
                                                ArtworkThumbnailView(urlString: playlist.coverUrl, cornerRadius: 7)
                                                    .frame(width: 28, height: 28)
                                                    .clipShape(IosSquircleShape(radius: 7))
                                                VStack(alignment: .leading, spacing: 1.5) {
                                                    Text(playlist.name)
                                                        .font(.system(size: 12.5, weight: .medium))
                                                        .foregroundColor(spec.primaryInk)
                                                        .lineLimit(1)
                                                    Text(playlist.trackCount > 0 ? "\(playlist.trackCount) 首 · \(playlist.shortSourceName)" : playlist.shortSourceName)
                                                        .font(.system(size: 10.5))
                                                        .foregroundColor(spec.secondaryInk)
                                                        .lineLimit(1)
                                                }
                                                Spacer(minLength: 0)
                                            }
                                            .padding(.horizontal, 8)
                                            .padding(.vertical, 5)
                                            .contentShape(IosSquircleShape(radius: 10))
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }
                        }
                    }
                }
                .frame(maxHeight: .infinity)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Text("同步你的云端歌单")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(spec.primaryInk)
                    Text("下载平台插件并登录账号后，个人歌单将自动呈现在此")
                        .font(.system(size: 11))
                        .foregroundColor(spec.secondaryInk)
                    Button(action: { selectedTab = 4 }) {
                        Text("连接账号")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundColor(spec.accentForegroundInk)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 5)
                            .background(spec.accentColor, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }
                .padding(11)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(spec.cardBg, in: IosSquircleShape(radius: 12))
                .overlay(
                    IosSquircleShape(radius: 12)
                        .strokeBorder(spec.hairline, lineWidth: 0.7)
                )
                .padding(.horizontal, 4)

                Spacer()
            }

            // 真实登录用户圆形头像账号条（支持直达平台与账号中心）
            Button(action: { selectedTab = 4 }) {
                HStack(spacing: 9) {
                    UserAvatarCircleView(
                        avatarUrl: activeAccount?.avatarUrl,
                        fallbackText: activeAccount?.nickname ?? "",
                        size: 28,
                        chipBg: spec.chipBg,
                        inkColor: spec.primaryInk
                    )

                    VStack(alignment: .leading, spacing: 1) {
                        Text(accountTitleText)
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                            .lineLimit(1)
                        Text(accountSubtitleText)
                            .font(.system(size: 10.5))
                            .foregroundColor(spec.secondaryInk)
                            .lineLimit(1)
                    }

                    Spacer(minLength: 0)

                    Image(systemName: "chevron.right")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(spec.secondaryInk.opacity(0.75))
                }
                .padding(.horizontal, 9)
                .padding(.vertical, 7)
                .background(spec.cardBg, in: IosSquircleShape(radius: 12))
                .overlay(
                    IosSquircleShape(radius: 12)
                        .strokeBorder(spec.hairline, lineWidth: 0.7)
                )
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .padding(.bottom, 4)

            HStack(spacing: 8) {
                Button(action: onImportLocal) {
                    HStack(spacing: 6) {
                        CodaIconView(kind: .localMusic, color: spec.primaryInk, size: 15)
                        Text("导入本地音频")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 9)
                    .codaLiquidGlass(in: Capsule(), interactive: true)
                }
                .buttonStyle(LiquidGlassButtonStyle())

                GeometryReader { proxy in
                    Button(action: {
                        let f = proxy.frame(in: .named("codaRootSpace"))
                        onToggleTheme(CGPoint(x: f.midX, y: f.midY))
                    }) {
                        CodaIconView(
                            kind: spec.isDark ? .themeLight : .themeDark,
                            color: spec.primaryInk,
                            size: 16
                        )
                        .frame(width: 36, height: 36)
                        .codaLiquidGlass(in: Circle(), interactive: true)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .help(spec.isDark ? "切换到浅色外观" : "切换到深色外观")
                }
                .frame(width: 36, height: 36)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 16)
        .frame(width: 236)
        .background(spec.sidebarBg)
        .overlay(alignment: .trailing) {
            Rectangle()
                .fill(spec.hairline)
                .frame(width: 0.75)
        }
    }

    private func sidebarGroupHeader(_ title: String) -> some View {
        Text(title)
            .font(.system(size: 11, weight: .semibold))
            .foregroundColor(spec.secondaryInk.opacity(0.75))
            .padding(.horizontal, 10)
            .padding(.bottom, 2)
    }

    private func navItem(
        title: String,
        kind: CodaIconKind,
        tag: Int,
        isSelectedOverride: Bool? = nil,
        customAction: (() -> Void)? = nil
    ) -> some View {
        let selected = isSelectedOverride ?? (selectedTab == tag)
        return Button(action: {
            if let customAction {
                customAction()
            } else {
                selectedTab = tag
            }
        }) {
            HStack(spacing: 10) {
                CodaIconView(kind: kind, color: selected ? spec.primaryInk : spec.secondaryInk, size: 17, isActive: selected)
                    .frame(width: 20)
                Text(title)
                    .font(.system(size: 13.5, weight: selected ? .semibold : .medium))
                    .foregroundColor(selected ? spec.primaryInk : spec.secondaryInk)
                Spacer()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background {
                if selected {
                    let base = spec.isDark ? Color.white : Color.black
                    LinearGradient(
                        stops: [
                            .init(color: base.opacity(0.0), location: 0.0),
                            .init(color: base.opacity(spec.isDark ? 0.13 : 0.075), location: 0.16),
                            .init(color: base.opacity(spec.isDark ? 0.09 : 0.05), location: 0.48),
                            .init(color: base.opacity(spec.isDark ? 0.03 : 0.016), location: 0.80),
                            .init(color: base.opacity(0.0), location: 1.0),
                        ],
                        startPoint: .leading,
                        endPoint: .trailing
                    )
                    .overlay(alignment: .top) {
                        LinearGradient(
                            colors: [.clear, spec.edgeTop.opacity(spec.isDark ? 0.85 : 0.55), .clear],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                        .frame(height: 0.7)
                    }
                    .overlay(alignment: .bottom) {
                        LinearGradient(
                            colors: [.clear, spec.edgeBottom.opacity(spec.isDark ? 0.9 : 0.5), .clear],
                            startPoint: .leading,
                            endPoint: .trailing
                        )
                        .frame(height: 0.7)
                    }
                }
            }
        }
        .buttonStyle(.plain)
    }
}
