// Apple 全端正在播放页公共播控组件：播控按钮行、音质选择浮层与液态高亮底栏开关按钮。

import SwiftUI

struct NowPlayingTransportRow: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    let compact: Bool
    let onCycleSleepTimer: () -> Void

    var body: some View {
        HStack {
            Button(action: { audio.cycleLoopMode() }) {
                Image(systemName: audio.loopMode.symbolName)
                    .font(.system(size: compact ? 15 : 17, weight: .medium))
                    .foregroundColor(.white.opacity(0.78))
                    .frame(width: 36, height: 36)
            }
            .buttonStyle(.plain)

            Spacer()

            Button(action: { audio.playPrevious() }) {
                Image(systemName: "backward.fill")
                    .font(.system(size: compact ? 24 : 28))
                    .foregroundColor(.white)
            }
            .buttonStyle(.plain)

            Spacer()

            Button(action: { audio.togglePlayPause() }) {
                Image(systemName: audio.isPlaying ? "pause.fill" : "play.fill")
                    .font(.system(size: compact ? 34 : 42))
                    .foregroundColor(.white)
                    .offset(x: audio.isPlaying ? 0 : 2)
                    .frame(width: 56, height: 56)
            }
            .buttonStyle(.plain)

            Spacer()

            Button(action: { audio.playNext(manual: true) }) {
                Image(systemName: "forward.fill")
                    .font(.system(size: compact ? 24 : 28))
                    .foregroundColor(.white)
            }
            .buttonStyle(.plain)

            Spacer()

            Button(action: onCycleSleepTimer) {
                if audio.sleepMinutesLeft > 0 {
                    Text("\(audio.sleepMinutesLeft)m")
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundColor(.white)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Color.white.opacity(0.16), in: Capsule())
                } else {
                    Image(systemName: "timer")
                        .font(.system(size: compact ? 15 : 17, weight: .medium))
                        .foregroundColor(.white.opacity(0.78))
                        .frame(width: 36, height: 36)
                }
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 4)
    }
}

struct NowPlayingQualityButton: View {
    @EnvironmentObject private var audio: NativeAudioPlayer
    @Binding var showQualityPicker: Bool

    var body: some View {
        let expandable = !audio.availableQualities.isEmpty
        Group {
            if expandable {
                Button(action: {
                    withAnimation(.spring(response: 0.30, dampingFraction: 0.76)) {
                        showQualityPicker.toggle()
                    }
                }) {
                    qualityPill(expandable: true)
                }
                .buttonStyle(.plain)
            } else {
                qualityPill(expandable: false)
            }
        }
        .onChange(of: audio.currentSong?.songKey) { _ in showQualityPicker = false }
        .onChange(of: expandable) { canExpand in
            if !canExpand { showQualityPicker = false }
        }
        .overlay(alignment: .bottom) {
            if expandable && showQualityPicker {
                qualityPickerPopover
                    .offset(y: -34)
                    .transition(.scale(scale: 0.90, anchor: .bottom).combined(with: .opacity))
            }
        }
    }

    private func qualityPill(expandable: Bool) -> some View {
        HStack(spacing: 5) {
            Text(audio.qualityLabel)
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(.white.opacity(0.92))
                .lineLimit(1)
            if expandable {
                Image(systemName: "chevron.down")
                    .font(.system(size: 8.5, weight: .bold))
                    .foregroundColor(.white.opacity(0.76))
                    .rotationEffect(.degrees(showQualityPicker ? 180 : 0))
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 3.5)
        .codaLiquidGlass(in: Capsule(), interactive: expandable, isOverlay: true)
    }

    private var qualityPickerPopover: some View {
        let tiers = audio.availableQualities
        let headerTitle = audio.qualitySourceName.isEmpty ? "选择播放音质" : "\(audio.qualitySourceName) · 播放音质"
        let activeId = audio.currentQualityId
        return VStack(alignment: .leading, spacing: 2) {
            Text(headerTitle)
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(.white.opacity(0.55))
                .lineLimit(1)
                .padding(.horizontal, 10)
                .padding(.top, 3)
                .padding(.bottom, 4)

            ScrollView(.vertical) {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(tiers) { tier in
                        let canSelect = tier.available && tier.selectable
                        let isSelected = activeId == tier.id
                        Button(action: {
                            guard canSelect else { return }
                            withAnimation(.spring(response: 0.24, dampingFraction: 0.80)) {
                                showQualityPicker = false
                            }
                            Task { await audio.switchQuality(to: tier.id) }
                        }) {
                            HStack(spacing: 8) {
                                if isSelected {
                                    Circle().fill(Color.white).frame(width: 5.5, height: 5.5)
                                }
                                Text(tier.title)
                                    .font(.system(size: 12.5, weight: isSelected ? .semibold : .medium))
                                    .foregroundColor(.white.opacity((isSelected ? 0.98 : 0.86) * (canSelect ? 1.0 : 0.42)))
                                    .lineLimit(1)
                                Spacer()
                                Text(canSelect ? tier.badge : (tier.reason ?? "不可用"))
                                    .font(.system(size: 10.5, weight: .medium).monospacedDigit())
                                    .foregroundColor(.white.opacity(canSelect ? 0.52 : 0.36))
                                    .lineLimit(1)
                            }
                            .padding(.horizontal, 10)
                            .frame(height: 28)
                            .background(isSelected ? Color.white.opacity(0.14) : Color.clear, in: IosSquircleShape(radius: 9))
                        }
                        .disabled(!canSelect)
                        .buttonStyle(.plain)
                    }
                }
            }
            .frame(height: CGFloat(min(6, tiers.count)) * 30)
        }
        .padding(6)
        .frame(width: 232)
        .codaLiquidGlass(in: IosSquircleShape(radius: 16), interactive: false, isOverlay: true)
    }
}

struct NowPlayingDockIconButton: View {
    let icon: String
    let active: Bool
    let badge: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack(alignment: .topTrailing) {
                if active {
                    Image(systemName: icon)
                        .font(.system(size: 15, weight: .medium))
                        .foregroundColor(Color(red: 0.08, green: 0.085, blue: 0.11))
                        .frame(width: 42, height: 42)
                        .background(Color.white.opacity(0.90), in: Circle())
                } else {
                    Image(systemName: icon)
                        .font(.system(size: 15, weight: .medium))
                        .foregroundColor(.white.opacity(0.88))
                        .frame(width: 42, height: 42)
                        .codaLiquidGlass(in: Circle(), interactive: true, isOverlay: true)
                }

                if !badge.isEmpty {
                    Text(badge)
                        .font(.system(size: 8.5, weight: .bold).monospacedDigit())
                        .foregroundColor(.white)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1.5)
                        .background(Color(red: 0.10, green: 0.11, blue: 0.14).opacity(0.90), in: Capsule())
                        .offset(x: 8, y: -4)
                }
            }
        }
        .buttonStyle(.plain)
    }
}

/// iOS 26 风格水状黏性 Metaball 横向展开功能球：Canvas alphaThreshold+blur 真实液滴拉丝，与左侧按钮严格对称确保居中输出胶囊 100% 对齐。
struct LiquidViscousActionDock: View {
    @Binding var expanded: Bool
    let commentBadge: String
    let commentsActive: Bool
    let queueActive: Bool
    let onOpenComments: () -> Void
    let onOpenQueue: () -> Void

    var body: some View {
        let step: CGFloat = 56
        ZStack(alignment: .trailing) {
            // GPU 真实水滴 Metaball 融合层（alphaThreshold + blur 产生黏性拉丝液桥）
            Canvas { context, size in
                context.addFilter(.alphaThreshold(min: 0.45, color: Color.white.opacity(0.16)))
                context.addFilter(.blur(radius: 9))
                context.drawLayer { ctx in
                    for id in [0, 1, 2] {
                        if let sym = ctx.resolveSymbol(id: id) {
                            ctx.draw(sym, at: CGPoint(x: size.width - 25, y: size.height * 0.5))
                        }
                    }
                }
            } symbols: {
                Circle().frame(width: 42, height: 42).tag(0)
                Circle()
                    .frame(width: 42, height: 42)
                    .scaleEffect(expanded ? 1.0 : 0.01)
                    .opacity(expanded ? 1.0 : 0.0)
                    .offset(x: expanded ? -step : 0)
                    .tag(1)
                Circle()
                    .frame(width: 42, height: 42)
                    .scaleEffect(expanded ? 1.0 : 0.01)
                    .opacity(expanded ? 1.0 : 0.0)
                    .offset(x: expanded ? -step * 2 : 0)
                    .tag(2)
            }
            .frame(width: 170, height: 54)
            .allowsHitTesting(false)
            .animation(.spring(response: 0.44, dampingFraction: 0.66), value: expanded)

            // 展开液滴：评论（左）
            if expanded {
                Button(action: onOpenComments) {
                    ZStack(alignment: .topTrailing) {
                        Image(systemName: "ellipsis.bubble.fill")
                            .font(.system(size: 15, weight: .medium))
                            .foregroundColor(commentsActive ? Color(red: 0.08, green: 0.085, blue: 0.11) : .white.opacity(0.90))
                            .frame(width: 42, height: 42)
                            .background(commentsActive ? Color.white.opacity(0.90) : Color.clear, in: Circle())

                        if !commentBadge.isEmpty {
                            Text(commentBadge)
                                .font(.system(size: 8.5, weight: .bold).monospacedDigit())
                                .foregroundColor(.white)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1.5)
                                .background(Color(red: 0.10, green: 0.11, blue: 0.14).opacity(0.90), in: Capsule())
                                .offset(x: 6, y: -4)
                        }
                    }
                }
                .buttonStyle(.plain)
                .offset(x: -step * 2 - 4)
                .transition(.scale(scale: 0.45).combined(with: .opacity))

                // 展开液滴：待播队列（中）
                Button(action: onOpenQueue) {
                    Image(systemName: "list.bullet")
                        .font(.system(size: 15, weight: .medium))
                        .foregroundColor(queueActive ? Color(red: 0.08, green: 0.085, blue: 0.11) : .white.opacity(0.90))
                        .frame(width: 42, height: 42)
                        .background(queueActive ? Color.white.opacity(0.90) : Color.clear, in: Circle())
                }
                .buttonStyle(.plain)
                .offset(x: -step - 4)
                .transition(.scale(scale: 0.45).combined(with: .opacity))
            }

            // 锚点主球（右）：静息三点严格 42pt 零白边，展开旋转形变为关闭叉号
            Button(action: {
                withAnimation(.spring(response: 0.44, dampingFraction: 0.66)) {
                    expanded.toggle()
                }
            }) {
                Image(systemName: expanded ? "xmark" : "ellipsis")
                    .font(.system(size: expanded ? 14 : 16, weight: .semibold))
                    .foregroundColor(.white.opacity(0.90))
                    .rotationEffect(.degrees(expanded ? 90 : 0))
                    .frame(width: 42, height: 42)
            }
            .buttonStyle(.plain)
            .padding(.trailing, 4)
        }
        .frame(width: 170, height: 54, alignment: .trailing)
    }
}
