// Apple 全端自适应主视图：支持 macOS/iPad 侧边栏、iPhone/iPod touch 紧凑底栏与横屏 Cover Flow。

import SwiftUI
import UniformTypeIdentifiers

struct MainRootView: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @State private var localTracks: [SongModel] = []
    @State private var showImporter = false
    @State private var showNowPlaying = false
    @State private var selectedTab = 0

    var body: some View {
        GeometryReader { geo in
            let isLandscapeCompact = geo.size.width > geo.size.height && geo.size.height < 430
            let pagePad = DeviceProfile.horizontalPagePadding(width: geo.size.width)

            ZStack(alignment: .bottom) {
                Color(red: 0.047, green: 0.051, blue: 0.071).ignoresSafeArea()

                if isLandscapeCompact && !localTracks.isEmpty {
                    // iPhone / iPod touch 横屏自动切换向经典致敬的 3D Cover Flow 封面流
                    CoverFlowView(tracks: localTracks) { idx in
                        audio.playTracks(localTracks, startIndex: idx)
                    }
                } else {
                    TabView(selection: $selectedTab) {
                        homeContent(pagePadding: pagePad)
                            .tabItem { Label("推荐", systemImage: "house.fill") }
                            .tag(0)

                        CoverFlowView(tracks: localTracks) { idx in
                            audio.playTracks(localTracks, startIndex: idx)
                        }
                        .tabItem { Label("封面流", systemImage: "square.stack.3d.forward.dottedline") }
                        .tag(1)

                        pluginsPlaceholder(pagePadding: pagePad)
                            .tabItem { Label("插件", systemImage: "puzzlepiece.extension.fill") }
                            .tag(2)
                    }
                    .accentColor(Color(red: 0.988, green: 0.235, blue: 0.267))
                }

                // 底部悬浮圆角迷你播放条
                if let song = audio.currentSong {
                    floatingMiniBar(song: song, compact: DeviceProfile.isCompactIPodTouch(width: geo.size.width))
                        .padding(.horizontal, DeviceProfile.isCompactIPodTouch(width: geo.size.width) ? 10 : 16)
                        .padding(.bottom, 58)
                }
            }
        }
        .sheet(isPresented: $showNowPlaying) {
            NowPlayingSheetView()
                .environmentObject(audio)
        }
        .fileImporter(isPresented: $showImporter, allowedContentTypes: [.audio], allowsMultipleSelection: true) { result in
            if case .success(let urls) = result {
                let imported = urls.map { url in
                    SongModel(
                        id: UUID().uuidString,
                        sourceId: "local",
                        title: url.deletingPathExtension().lastPathComponent,
                        artistText: "本地离线音频",
                        localFileUrl: url
                    )
                }
                localTracks.insert(contentsOf: imported, at: 0)
            }
        }
    }

    private func homeContent(pagePadding: CGFloat) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                Text("Coda-Omni")
                    .font(.system(size: 28, weight: .bold))
                    .foregroundColor(.white)

                VStack(alignment: .leading, spacing: 10) {
                    Text("好的音乐，没有“围墙”。")
                        .font(.headline)
                        .foregroundColor(.white)
                    Text("Apple 全端原生（支持 iPhone / iPad / iPod touch iOS 15+ / Mac）。纯净宿主，不内置任何第三方平台插件。")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.7))

                    Button(action: { showImporter = true }) {
                        Label("导入本地音频离线聆听", systemImage: "folder.badge.plus")
                            .font(.subheadline.weight(.semibold))
                            .padding(.horizontal, 16)
                            .padding(.vertical, 10)
                            .background(Color(red: 0.988, green: 0.235, blue: 0.267))
                            .foregroundColor(.white)
                            .clipShape(Capsule())
                    }
                }
                .padding(18)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))

                ForEach(Array(localTracks.enumerated()), id: \.element.id) { idx, song in
                    Button(action: { audio.playTracks(localTracks, startIndex: idx) }) {
                        HStack(spacing: 12) {
                            Text("\(idx + 1)")
                                .font(.caption.monospacedDigit())
                                .foregroundColor(.white.opacity(0.5))
                                .frame(width: 24)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(song.title)
                                    .font(.subheadline.weight(.medium))
                                    .foregroundColor(.white)
                                    .lineLimit(1)
                                Text(song.artistText)
                                    .font(.caption)
                                    .foregroundColor(.white.opacity(0.62))
                                    .lineLimit(1)
                            }
                            Spacer()
                            Image(systemName: "play.fill")
                                .font(.caption)
                                .foregroundColor(.white.opacity(0.6))
                        }
                        .padding(.vertical, 10)
                        .padding(.horizontal, 12)
                        .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
                    }
                }
            }
            .padding(.horizontal, pagePadding)
            .padding(.top, 16)
            .padding(.bottom, 130)
        }
    }

    private func pluginsPlaceholder(pagePadding: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("插件与音源")
                .font(.title2.bold())
                .foregroundColor(.white)
            Text("本机内置 JavaScriptCore 隔离沙盒，兼容用户自行导入的标准 .codaplugin（格式 1）插件包。为遵守合规边界，本应用不预置任何平台插件。")
                .font(.subheadline)
                .foregroundColor(.white.opacity(0.72))
            Spacer()
        }
        .padding(pagePadding)
    }

    private func floatingMiniBar(song: SongModel, compact: Bool) -> some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(song.title)
                    .font(compact ? .caption.weight(.semibold) : .subheadline.weight(.semibold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Text(song.artistText)
                    .font(.caption2)
                    .foregroundColor(.white.opacity(0.68))
                    .lineLimit(1)
            }
            Spacer()
            Button(action: { audio.togglePlayPause() }) {
                Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                    .foregroundColor(.white)
                    .frame(width: 36, height: 36)
                    .background(Color(red: 0.988, green: 0.235, blue: 0.267), in: Circle())
            }
            Button(action: { audio.playNext(manual: true) }) {
                Image(systemName: "forward.fill")
                    .foregroundColor(.white)
                    .frame(width: 32, height: 32)
            }
        }
        .padding(.horizontal, 14)
        .frame(height: compact ? 54 : 64)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .onTapGesture { showNowPlaying = true }
    }
}
