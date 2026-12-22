// Apple 全端全局悬浮液态玻璃浮层：3 秒居中轻提示、顶部滚动雾化遮罩与右侧/底部播放列表抽屉。

import SwiftUI
import UniformTypeIdentifiers

/// 全局居中 3 秒液态玻璃轻提示：响应 audio.toastPayload，弹簧入场并自动消隐。
struct CenterLiquidToastOverlay: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let spec: CodaLiquidGlassSpec

    var body: some View {
        ZStack {
            if let payload = audio.toastPayload {
                HStack(spacing: 11) {
                    ZStack {
                        IosSquircleShape(radius: 9)
                            .fill(spec.chipBg)
                            .frame(width: 26, height: 26)
                        Image(systemName: "music.note")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(spec.primaryInk)
                    }

                    Text(payload.message)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(spec.primaryInk)
                        .multilineTextAlignment(.leading)
                        .lineLimit(3)
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 12)
                .frame(maxWidth: 420)
                .codaLiquidGlass(in: IosSquircleShape(radius: 20), interactive: false)
                .padding(.horizontal, 28)
                .transition(.scale(scale: 0.92).combined(with: .opacity))
                .id(payload.id)
                .task(id: payload.id) {
                    try? await Task.sleep(nanoseconds: 3_000_000_000)
                    guard !Task.isCancelled else { return }
                    withAnimation(.easeInOut(duration: 0.24)) {
                        audio.clearToast(matching: payload.id)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .allowsHitTesting(false)
        .animation(.spring(response: 0.34, dampingFraction: 0.78), value: audio.toastPayload?.id)
    }
}

/// 顶部滚动渐隐雾化遮罩：覆盖顶部 52pt，避免页面标题与卡片在滚动时与右上角悬浮液态玻璃圆钮视觉碰撞。
struct TopScrollDissolveMist: View {
    let spec: CodaLiquidGlassSpec

    var body: some View {
        LinearGradient(
            stops: [
                .init(color: spec.pageBg, location: 0.0),
                .init(color: spec.pageBg.opacity(0.76), location: 0.48),
                .init(color: Color.clear, location: 1.0),
            ],
            startPoint: .top,
            endPoint: .bottom
        )
        .frame(height: 52)
        .frame(maxWidth: .infinity, alignment: .top)
        .allowsHitTesting(false)
    }
}

/// 全局悬浮液态玻璃播放列表抽屉：宽屏右贴边悬浮卡片，紧凑屏底部上浮面板，支持切歌、移除单首、切循环与清空。
struct PlayQueueDrawerOverlay: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let isWide: Bool
    let spec: CodaLiquidGlassSpec
    let onGoHome: () -> Void
    let onDismiss: () -> Void
    @State private var draggingQueueKey: String? = nil

    var body: some View {
        ZStack(alignment: isWide ? .trailing : .bottom) {
            Color.black.opacity(spec.isDark ? 0.32 : 0.16)
                .ignoresSafeArea()
                .onTapGesture(perform: onDismiss)

            drawerContent
                .frame(width: isWide ? 376 : nil)
                .frame(maxWidth: isWide ? 376 : .infinity)
                .frame(maxHeight: isWide ? .infinity : 460)
                .codaLiquidGlass(in: IosSquircleShape(radius: 22), interactive: false)
                .padding(.top, isWide ? 48 : 0)
                .padding(.bottom, isWide ? 86 : 16)
                .padding(.horizontal, isWide ? 14 : 12)
                .transition(
                    isWide
                        ? .move(edge: .trailing).combined(with: .opacity)
                        : .move(edge: .bottom).combined(with: .opacity)
                )
        }
    }

    private var drawerContent: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                HStack(alignment: .firstTextBaseline, spacing: 7) {
                    Text("播放列表")
                        .font(.system(size: 16.5, weight: .bold))
                        .foregroundColor(spec.primaryInk)
                    Text("\(audio.queue.count) 首")
                        .font(.system(size: 11.5).monospacedDigit())
                        .foregroundColor(spec.secondaryInk)
                }

                Spacer()

                Button(action: { audio.cycleLoopMode() }) {
                    HStack(spacing: 4) {
                        Image(systemName: audio.loopMode.symbolName)
                            .font(.system(size: 11, weight: .semibold))
                        Text(audio.loopMode.displayName)
                            .font(.system(size: 11, weight: .medium))
                    }
                    .foregroundColor(spec.primaryInk)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(spec.chipBg, in: Capsule())
                }
                .buttonStyle(LiquidGlassButtonStyle())

                if !audio.queue.isEmpty {
                    Button(action: { audio.clearQueue() }) {
                        Text("清空")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(spec.secondaryInk)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(spec.chipBg, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                }

                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundColor(spec.secondaryInk)
                        .frame(width: 28, height: 28)
                        .background(spec.chipBg, in: Circle())
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }
            .padding(.horizontal, 16)
            .padding(.top, 16)
            .padding(.bottom, 12)

            Rectangle()
                .fill(spec.hairline)
                .frame(height: 0.7)

            if audio.queue.isEmpty {
                VStack(spacing: 12) {
                    ZStack {
                        IosSquircleShape(radius: 16)
                            .fill(spec.inputBg)
                            .frame(width: 54, height: 54)
                        Image(systemName: "music.note.list")
                            .font(.system(size: 22, weight: .medium))
                            .foregroundColor(spec.secondaryInk)
                    }
                    Text("播放列表还是空的")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(spec.primaryInk)
                    Text("在主页或搜索中点击任意歌曲，或长按选择「加入播放列表」即可构建待播队列")
                        .font(.system(size: 12))
                        .foregroundColor(spec.secondaryInk)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 24)
                    Button(action: {
                        onDismiss()
                        onGoHome()
                    }) {
                        Text("去主页发现音乐")
                            .font(.system(size: 12.5, weight: .semibold))
                            .foregroundColor(spec.accentForegroundInk)
                            .padding(.horizontal, 18)
                            .padding(.vertical, 8)
                            .background(spec.accentColor, in: Capsule())
                    }
                    .buttonStyle(LiquidGlassButtonStyle())
                    .padding(.top, 4)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.vertical, 32)
            } else {
                ScrollView(showsIndicators: false) {
                    LazyVStack(spacing: 4) {
                        ForEach(Array(audio.queue.enumerated()), id: \.offset) { idx, item in
                            let isCurrent = idx == audio.cursor
                            HStack(spacing: 10) {
                                Button(action: { audio.playTracks(audio.queue, startIndex: idx) }) {
                                    HStack(spacing: 10) {
                                        ZStack {
                                            ArtworkThumbnailView(urlString: item.coverUrl, cornerRadius: 8)
                                                .frame(width: 40, height: 40)
                                                .clipShape(IosSquircleShape(radius: 8))
                                            if isCurrent && audio.isPlaying {
                                                IosSquircleShape(radius: 8)
                                                    .fill(Color.black.opacity(0.42))
                                                    .frame(width: 40, height: 40)
                                                ThreeBarEqualizerView(color: .white)
                                            }
                                        }
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.title)
                                                .font(.system(size: 13, weight: isCurrent ? .bold : .medium))
                                                .foregroundColor(isCurrent ? spec.accentColor : spec.primaryInk)
                                                .lineLimit(1)
                                            Text(item.artistText)
                                                .font(.system(size: 11.5))
                                                .foregroundColor(spec.secondaryInk)
                                                .lineLimit(1)
                                        }
                                        Spacer()
                                        Text(MusicFormatters.formatDuration(ms: item.durationMs))
                                            .font(.system(size: 11).monospacedDigit())
                                            .foregroundColor(spec.secondaryInk)
                                    }
                                }
                                .buttonStyle(.plain)

                                Image(systemName: "line.3.horizontal")
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundColor(spec.secondaryInk.opacity(0.75))
                                    .frame(width: 24, height: 24)

                                Button(action: { audio.removeFromQueue(at: idx) }) {
                                    Image(systemName: "xmark")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundColor(spec.secondaryInk)
                                        .frame(width: 24, height: 24)
                                        .background(spec.chipBg.opacity(0.75), in: Circle())
                                }
                                .buttonStyle(.plain)
                                .help("从播放列表移除")
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .background(
                                isCurrent ? spec.chipBg : Color.clear,
                                in: IosSquircleShape(radius: 12)
                            )
                            .onDrag {
                                draggingQueueKey = item.songKey
                                return NSItemProvider(object: item.songKey as NSString)
                            }
                            .onDrop(of: [.plainText], delegate: QueueRowDropDelegate(
                                targetKey: item.songKey,
                                draggingKey: $draggingQueueKey,
                                audio: audio
                            ))
                        }
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 10)
                }
            }
        }
    }
}
