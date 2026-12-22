// Apple 全端「新发现」视图：1:1 对齐 PC Windows 新发现大页（随机主题、换一批、热词带、平台筛选与单曲/歌手/专辑三段探索）。

import SwiftUI

struct DiscoverView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let authPlatforms: [PlatformAccountSummary]
    let pagePadding: CGFloat
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onOpenPlatforms: () -> Void

    @State private var selectedSourceId = "aggregate"
    @State private var hotKeywords: [String] = []
    @State private var topic = ""
    @State private var songs: [SongModel] = []
    @State private var artists: [ArtistSummaryModel] = []
    @State private var albums: [AlbumSummaryModel] = []
    @State private var loading = false
    @State private var expandAllSongs = false
    @State private var openedArtist: ArtistSummaryModel? = nil
    @State private var openedAlbum: AlbumSummaryModel? = nil
    @State private var albumTracks: [SongModel] = []
    @State private var loadingAlbum = false

    private var enabledPlatforms: [PlatformAccountSummary] {
        authPlatforms.filter(\.enabled)
    }

    var body: some View {
        let hasOverlay = openedArtist != nil || openedAlbum != nil
        // ZStack 叠加层导航：底层「新发现」所有纵/横向 ScrollView 位置与数据完整保活，返回零重刷
        ZStack {
            discoverScrollBody
                .allowsHitTesting(!hasOverlay)

            if let alb = openedAlbum {
                HomePlaylistDetailView(
                    title: alb.name,
                    subtitle: alb.subtitleText,
                    coverUrl: alb.coverUrl,
                    badgeText: "专辑唱片",
                    tracks: albumTracks,
                    isLoading: loadingAlbum,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    onBack: {
                        openedAlbum = nil
                        albumTracks = []
                    },
                    onOpenArtist: { song in
                        openedAlbum = nil
                        let artistName = song.artistText.split(separator: "/").first.map { String($0).trimmingCharacters(in: .whitespaces) } ?? song.artistText
                        openedArtist = ArtistSummaryModel(id: song.artistId, sourceId: song.sourceId, name: artistName)
                    }
                )
                .background(spec.pageBg.ignoresSafeArea())
                .task(id: alb.albumKey) {
                    if let cached = DetailPageMemoryCache.shared.album(for: alb.albumKey) {
                        albumTracks = cached
                        loadingAlbum = false
                        return
                    }
                    loadingAlbum = true
                    let fetched = await audio.bridge.fetchAlbumDetail(
                        sourceId: alb.sourceId,
                        albumId: alb.id,
                        name: alb.name,
                        artist: alb.artistName
                    )
                    DetailPageMemoryCache.shared.storeAlbum(fetched, for: alb.albumKey)
                    albumTracks = fetched
                    loadingAlbum = false
                }
            }

            if let ar = openedArtist {
                ArtistDetailView(
                    sourceId: ar.sourceId,
                    artistId: ar.id,
                    artistName: ar.name,
                    pagePadding: pagePadding,
                    isWide: isWide,
                    spec: spec,
                    onBack: { openedArtist = nil },
                    onOpenAlbum: { alb in
                        openedArtist = nil
                        openedAlbum = alb
                    }
                )
                .background(spec.pageBg.ignoresSafeArea())
            }
        }
    }

    private var discoverScrollBody: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 16) {
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("新发现")
                            .font(.system(size: isWide ? 32 : 28, weight: .bold))
                            .foregroundColor(spec.primaryInk)
                        Text(topic.isEmpty ? "跨全平台随机探索单曲、歌手与专辑" : "随机探索 · 热门主题「\(topic)」")
                            .font(.system(size: 12.5))
                            .foregroundColor(spec.secondaryInk)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 8)
                    Button(action: { Task { await loadDiscover(forceShuffle: true) } }) {
                        Label("换一批", systemImage: "arrow.clockwise")
                            .font(.system(size: 12, weight: .medium))
                            .foregroundColor(spec.primaryInk)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                            .background(spec.cardBg, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .disabled(loading)
                }
                .padding(.trailing, isWide ? 44 : 52)

                if !hotKeywords.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(hotKeywords, id: \.self) { kw in
                                let active = kw.caseInsensitiveCompare(topic) == .orderedSame
                                Button(action: {
                                    expandAllSongs = false
                                    Task { await loadDiscover(topicOverride: kw, forceShuffle: true) }
                                }) {
                                    Text(kw)
                                        .font(.system(size: 12.5, weight: active ? .semibold : .medium))
                                        .foregroundColor(active ? spec.primaryInk : spec.secondaryInk)
                                        .padding(.horizontal, 13)
                                        .padding(.vertical, 6.5)
                                        .background(active ? spec.chipBg : spec.cardBg, in: Capsule())
                                }
                                .buttonStyle(LiquidGlassButtonStyle())
                            }
                        }
                        .padding(.trailing, 24)
                    }
                    .modifier(TrailingSoftFadeMask())
                }

                if !enabledPlatforms.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            platformChip(id: "aggregate", label: "综合", pf: nil)
                            ForEach(enabledPlatforms, id: \.sourceId) { pf in
                                platformChip(id: pf.sourceId, label: pf.shortName, pf: pf)
                            }
                        }
                        .padding(.trailing, 24)
                    }
                    .modifier(TrailingSoftFadeMask())
                }

                if enabledPlatforms.isEmpty {
                    VStack(spacing: 10) {
                        Text("下载音乐平台插件即可探索新发现")
                            .font(.system(size: 15.5, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                        Text("前往平台中心按需安装任意平台扩展后，此处将自动呈现热门主题单曲、歌手与专辑。")
                            .font(.system(size: 12.5))
                            .foregroundColor(spec.secondaryInk)
                            .multilineTextAlignment(.center)
                        Button(action: onOpenPlatforms) {
                            Text("前往平台中心")
                                .font(.system(size: 13, weight: .semibold))
                                .padding(.horizontal, 16)
                                .padding(.vertical, 8)
                                .background(spec.accentColor, in: Capsule())
                                .foregroundColor(spec.accentForegroundInk)
                        }
                        .buttonStyle(LiquidGlassButtonStyle())
                    }
                    .frame(maxWidth: .infinity)
                    .padding(24)
                    .codaLiquidGlass(in: IosSquircleShape(radius: 20), interactive: false)
                } else if loading && songs.isEmpty && artists.isEmpty && albums.isEmpty {
                    VStack(spacing: 10) {
                        ProgressView().tint(spec.accentColor)
                        Text("正在探索全平台热门单曲、歌手与专辑…")
                            .font(.system(size: 13))
                            .foregroundColor(spec.secondaryInk)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 56)
                } else {
                    if !songs.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            HStack {
                                SectionHeaderView(title: "单曲", primaryInk: spec.primaryInk, secondaryInk: spec.secondaryInk) {
                                    if songs.count > 6 { expandAllSongs.toggle() }
                                }
                                Spacer()
                                if songs.count > 6 {
                                    Button(expandAllSongs ? "收起" : "全部 \(songs.count) 首") {
                                        expandAllSongs.toggle()
                                    }
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundColor(spec.secondaryInk)
                                    .buttonStyle(.plain)
                                }
                            }
                            TrackListView(
                                tracks: expandAllSongs ? songs : Array(songs.prefix(6)),
                                accentColor: spec.accentColor,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                hairline: spec.hairline,
                                onOpenArtist: { song in
                                    let artistName = song.artistText.split(separator: "/").first.map { String($0).trimmingCharacters(in: .whitespaces) } ?? song.artistText
                                    openedArtist = ArtistSummaryModel(id: song.artistId, sourceId: song.sourceId, name: artistName)
                                }
                            )
                        }
                    }

                    if !artists.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(title: "歌手", primaryInk: spec.primaryInk, secondaryInk: spec.secondaryInk)
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 14) {
                                    ForEach(artists, id: \.artistKey) { artist in
                                        Button(action: { openedArtist = artist }) {
                                            VStack(spacing: 7) {
                                                ArtworkThumbnailView(urlString: artist.avatarUrl, cornerRadius: 39)
                                                    .frame(width: 78, height: 78)
                                                    .clipShape(Circle())
                                                Text(artist.name)
                                                    .font(.system(size: 12, weight: .medium))
                                                    .foregroundColor(spec.primaryInk)
                                                    .lineLimit(1)
                                                    .frame(width: 82)
                                            }
                                        }
                                        .buttonStyle(LiquidGlassButtonStyle())
                                    }
                                }
                                .padding(.trailing, 20)
                            }
                            .modifier(TrailingSoftFadeMask())
                        }
                    }

                    if !albums.isEmpty {
                        VStack(alignment: .leading, spacing: 12) {
                            SectionHeaderView(title: "专辑", primaryInk: spec.primaryInk, secondaryInk: spec.secondaryInk)
                            AppleMusicAlbumShelf(
                                albums: albums,
                                isWide: isWide,
                                primaryInk: spec.primaryInk,
                                secondaryInk: spec.secondaryInk,
                                activeAlbumKey: nil,
                                isAudioPlaying: audio.isPlaying,
                                onOpenAlbum: { openedAlbum = $0 },
                                onQuickPlayAlbum: { alb in
                                    Task {
                                        let loaded = await audio.bridge.fetchAlbumDetail(
                                            sourceId: alb.sourceId, albumId: alb.id, name: alb.name, artist: alb.artistName
                                        )
                                        if !loaded.isEmpty {
                                            await MainActor.run {
                                                audio.playTracks(loaded, startIndex: 0)
                                            }
                                        }
                                    }
                                }
                            )
                        }
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, isWide ? 18 : 14)
            .padding(.bottom, 146)
        }
        .task {
            if songs.isEmpty && !enabledPlatforms.isEmpty {
                await loadDiscover(forceShuffle: false)
            }
        }
    }

    private func platformChip(id: String, label: String, pf: PlatformAccountSummary?) -> some View {
        let active = selectedSourceId == id
        return Button(action: {
            selectedSourceId = id
            expandAllSongs = false
            Task { await loadDiscover(forceShuffle: true) }
        }) {
            HStack(spacing: 6) {
                if let pf {
                    PlatformLogoView(
                        sourceId: pf.sourceId, name: label, iconUrl: pf.iconUrl,
                        brandColorHex: pf.brandColor, glyph: pf.glyph, size: 15, radius: 4
                    )
                }
                Text(label)
                    .font(.system(size: 12, weight: active ? .semibold : .medium))
                    .foregroundColor(active ? spec.accentForegroundInk : spec.primaryInk)
            }
            .padding(.horizontal, 12.5)
            .padding(.vertical, 7)
            .background(active ? spec.accentColor : spec.cardBg, in: Capsule())
        }
        .buttonStyle(LiquidGlassButtonStyle())
    }

    private func loadDiscover(topicOverride: String? = nil, forceShuffle: Bool) async {
        loading = true
        defer { loading = false }
        if hotKeywords.isEmpty || forceShuffle {
            let fetched = await audio.bridge.fetchHotSearchKeywords(sourceId: selectedSourceId)
            if !fetched.isEmpty { hotKeywords = fetched }
        }
        let chosen: String
        if let override = topicOverride, !override.isEmpty {
            chosen = override
        } else {
            let pool = hotKeywords.filter { $0 != topic }
            chosen = (pool.isEmpty ? hotKeywords : pool).randomElement() ?? ""
        }
        guard !chosen.isEmpty else { return }
        topic = chosen
        async let sTask = audio.bridge.aggregateSearchSongs(keyword: chosen, sourceId: selectedSourceId)
        async let arTask = audio.bridge.aggregateSearchArtists(keyword: chosen, sourceId: selectedSourceId)
        async let alTask = audio.bridge.aggregateSearchAlbums(keyword: chosen, sourceId: selectedSourceId)
        let (s, ar, al) = await (sTask, arTask, alTask)
        songs = topicOverride == nil ? s.shuffled() : s
        artists = topicOverride == nil ? ar.shuffled() : ar
        albums = topicOverride == nil ? al.shuffled() : al
    }
}
