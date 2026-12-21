// Apple 全端聚合搜索页视图：支持本地离线曲目与 Bridge 多平台音源联合检索。

import SwiftUI

struct SearchView: View {
    @Binding var searchKeyword: String
    let searchResults: [SongModel]
    let pagePadding: CGFloat
    let accentColor: Color
    let primaryInk: Color
    let secondaryInk: Color
    let hairline: Color
    let onSearch: () async -> Void

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 16) {
                Text("搜索")
                    .font(.system(size: 32, weight: .bold))
                    .foregroundColor(primaryInk)

                HStack(spacing: 10) {
                    HStack(spacing: 8) {
                        Image(systemName: "magnifyingglass")
                            .foregroundColor(secondaryInk)
                        TextField("搜索歌曲、歌手或专辑...", text: $searchKeyword)
                            .textFieldStyle(.plain)
                            .foregroundColor(primaryInk)
                            .onSubmit { Task { await onSearch() } }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 11)
                    .codaLiquidGlass(in: Capsule(), interactive: false)

                    Button(action: { Task { await onSearch() } }) {
                        Text("搜索")
                            .font(.system(size: 14, weight: .semibold))
                            .padding(.horizontal, 18)
                            .padding(.vertical, 11)
                            .background(accentColor, in: Capsule())
                            .foregroundColor(.white)
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                if !searchResults.isEmpty {
                    TrackListView(
                        tracks: searchResults,
                        accentColor: accentColor,
                        primaryInk: primaryInk,
                        secondaryInk: secondaryInk,
                        hairline: hairline
                    )
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 18)
            .padding(.bottom, 136)
        }
    }
}
