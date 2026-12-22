// Apple 全端跨平台用户歌单分组组件：极简杂志风下划线文字标签栏与大屏平台分组标题行。

import SwiftUI

struct ApplePlaylistGroupFilterBar: View {
    let groups: [PlaylistGroupSection]
    let totalCount: Int
    @Binding var selectedGroupId: String
    let spec: CodaLiquidGlassSpec
    @Namespace private var tabNamespace

    private var isMultiPlatform: Bool {
        Set(groups.map { $0.sourceId }).count > 1
    }

    var body: some View {
        if groups.count > 1 {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 20) {
                    editorialTab(
                        id: "all",
                        sourceId: nil,
                        sourceName: "",
                        title: "全部",
                        count: totalCount
                    )
                    ForEach(groups) { group in
                        editorialTab(
                            id: group.id,
                            sourceId: isMultiPlatform ? group.sourceId : nil,
                            sourceName: group.sourceName,
                            title: group.chipLabel(multiPlatform: isMultiPlatform),
                            count: group.playlists.count
                        )
                    }
                }
                .padding(.horizontal, 2)
                .padding(.trailing, 20)
            }
            .modifier(TrailingSoftFadeMask())
        }
    }

    private func editorialTab(
        id: String,
        sourceId: String?,
        sourceName: String,
        title: String,
        count: Int
    ) -> some View {
        let active = selectedGroupId == id
        return Button(action: {
            withAnimation(.spring(response: 0.30, dampingFraction: 0.80)) {
                selectedGroupId = id
            }
        }) {
            VStack(spacing: 5) {
                HStack(spacing: 5) {
                    if let sourceId {
                        PlatformLogoView(sourceId: sourceId, name: sourceName, size: 13, radius: 3.5)
                    }
                    Text(title)
                        .font(.system(size: 13.5, weight: active ? .semibold : .medium))
                        .foregroundColor(active ? spec.primaryInk : spec.secondaryInk.opacity(0.76))
                        .lineLimit(1)
                    Text("\(count)")
                        .font(.system(size: 11.5).monospacedDigit())
                        .foregroundColor(active ? spec.secondaryInk : spec.secondaryInk.opacity(0.55))
                }
                ZStack {
                    Color.clear.frame(height: 2.2)
                    if active {
                        Capsule()
                            .fill(spec.primaryInk)
                            .frame(width: 18, height: 2.2)
                            .matchedGeometryEffect(id: "playlistGroupIndicator", in: tabNamespace)
                    }
                }
            }
            .padding(.vertical, 2)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

struct ApplePlaylistGroupSectionHeader: View {
    let section: PlaylistGroupSection
    let spec: CodaLiquidGlassSpec

    var body: some View {
        HStack(spacing: 8) {
            PlatformLogoView(
                sourceId: section.sourceId,
                name: section.sourceName,
                size: 18,
                radius: 5
            )
            Text(section.sectionTitle)
                .font(.system(size: 16, weight: .bold))
                .foregroundColor(spec.primaryInk)
                .lineLimit(1)
            Spacer(minLength: 0)
            Text("\(section.playlists.count) 个")
                .font(.system(size: 12, weight: .medium).monospacedDigit())
                .foregroundColor(spec.secondaryInk)
        }
        .padding(.top, 6)
    }
}
