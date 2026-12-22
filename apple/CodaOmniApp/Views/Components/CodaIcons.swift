// Apple 全端 iOS 纯色实心 + 细微银盐颗粒噪点矢量图标体系、官方平台真实 Logo 与径向水光波纹层。

import SwiftUI

enum CodaIconKind {
    case home
    case search
    case explore
    case nowPlaying
    case liked
    case report
    case allPlatforms
    case library
    case coverFlow
    case platforms
    case localMusic
    case desktopLyrics
    case settings
    case themeLight
    case themeDark
}

/// 确定性极微电影银盐颗粒噪点纹理（与正在播放舞台胶片噪点同源，严格裁切至图标纯实心轮廓内部）。
struct CodaIconFilmGrainOverlay: View {
    var opacity: Double = 0.20

    var body: some View {
        Canvas(opaque: false, colorMode: .linear, rendersAsynchronously: false) { context, size in
            let cols = max(6, min(20, Int(size.width * 0.72)))
            let rows = max(6, min(20, Int(size.height * 0.72)))
            let cellW = size.width / CGFloat(cols)
            let cellH = size.height / CGFloat(rows)
            var state: UInt32 = 0x5A17_C93D
            for r in 0..<rows {
                for c in 0..<cols {
                    state ^= state << 13
                    state ^= state >> 17
                    state ^= state << 5
                    let a = Int(state & 0xFF)
                    let b = Int((state >> 8) & 0xFF)
                    let centered = Double(((a + b) >> 1) - 128) / 128.0
                    let strength = abs(centered) * opacity
                    if strength < 0.025 { continue }
                    let tone: Color = centered >= 0
                        ? Color.white.opacity(strength * 0.85)
                        : Color.black.opacity(strength * 0.92)
                    let rect = CGRect(x: CGFloat(c) * cellW, y: CGFloat(r) * cellH, width: cellW, height: cellH)
                    context.fill(Path(rect), with: .color(tone))
                }
            }
        }
        .allowsHitTesting(false)
    }
}

extension View {
    /// 为任意纯色 SF Symbol / 矢量小图标叠加严格裁切在图形轮廓内的细微银盐颗粒噪点质感。
    func codaIconFilmGrain(opacity: Double = 0.20) -> some View {
        self.overlay(
            CodaIconFilmGrainOverlay(opacity: opacity)
                .mask(self)
        )
    }
}

/// 纯原生 SwiftUI iOS 纯色实心 + 银盐微颗粒矢量图标（全端统一 1:1 对齐，零空心细线）。
struct CodaIconView: View {
    let kind: CodaIconKind
    let color: Color
    var size: CGFloat = 18
    var isActive: Bool = false

    private var sfSymbolName: String {
        switch kind {
        case .home: return "house.fill"
        case .search: return "magnifyingglass"
        case .explore: return "safari.fill"
        case .nowPlaying: return "waveform"
        case .liked: return "heart.fill"
        case .report: return "clock.fill"
        case .allPlatforms: return "square.grid.2x2.fill"
        case .library: return "square.stack.fill"
        case .coverFlow: return "rectangle.stack.fill"
        case .platforms: return "person.fill"
        case .localMusic: return "arrow.down.circle.fill"
        case .desktopLyrics: return "quote.bubble.fill"
        case .settings: return "gearshape.fill"
        case .themeLight: return "sun.max.fill"
        case .themeDark: return "moon.fill"
        }
    }

    private var symbolWeight: Font.Weight {
        switch kind {
        case .search, .nowPlaying:
            return .bold
        default:
            return isActive ? .semibold : .medium
        }
    }

    var body: some View {
        Image(systemName: sfSymbolName)
            .font(.system(size: size * 0.88, weight: symbolWeight))
            .foregroundColor(color)
            .codaIconFilmGrain(opacity: isActive ? 0.22 : 0.18)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// 官方真实音乐平台图标视图（加载 Assets.xcassets 中的高清官方 Logo）。
struct PlatformLogoView: View {
    let sourceId: String
    let name: String
    var size: CGFloat = 34
    var radius: CGFloat = 8

    private static let builtinIds: Set<String> = ["netease", "qqmusic", "kugou", "kuwo", "qishui", "itunes", "bilibili"]

    var body: some View {
        let key = sourceId.lowercased()
        if Self.builtinIds.contains(key) {
            Image("platform_\(key)")
                .resizable()
                .aspectRatio(contentMode: .fill)
                .frame(width: size, height: size)
                .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
        } else {
            ZStack {
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .fill(Color.primary.opacity(0.10))
                Text(String((name.isEmpty ? sourceId : name).prefix(1)).uppercased())
                    .font(.system(size: max(11, size * 0.44), weight: .bold))
                    .foregroundColor(.primary)
            }
            .frame(width: size, height: size)
        }
    }
}

/// Apple 原生高性能径向水光波纹主题切换层（LeiBox / Byunie 风格，零 WebView）。
struct ThemeWaveRippleOverlay: View {
    let triggerDate: Date?
    let origin: CGPoint
    let toLight: Bool

    private let duration: TimeInterval = 0.72

    var body: some View {
        if let start = triggerDate {
            TimelineView(.animation) { timeline in
                let elapsed = timeline.date.timeIntervalSince(start)
                if elapsed >= 0 && elapsed < duration {
                    let k = min(max(elapsed / duration, 0), 1)
                    let ease = 1.0 - pow(1.0 - k, 2.4)
                    let fade = pow(1.0 - k, 0.72) * min(1.0, k * 14.0 + 0.35)

                    Canvas { context, size in
                        let maxR = CGFloat(max(
                            hypot(Double(origin.x), Double(origin.y)),
                            hypot(Double(size.width - origin.x), Double(origin.y)),
                            hypot(Double(origin.x), Double(size.height - origin.y)),
                            hypot(Double(size.width - origin.x), Double(size.height - origin.y))
                        )) + 84
                        let r = max(2, maxR * CGFloat(ease))
                        let outerR = r + 42
                        let stops: [Gradient.Stop] = toLight ? [
                            .init(color: .clear, location: max(0, (r - 96) / outerR)),
                            .init(color: Color(red: 0.42, green: 0.78, blue: 1.0).opacity(0.16 * fade), location: max(0, (r - 36) / outerR)),
                            .init(color: Color.white.opacity(0.76 * fade), location: min(0.99, r / outerR)),
                            .init(color: Color(red: 0.52, green: 0.68, blue: 1.0).opacity(0.24 * fade), location: min(0.996, (r + 14) / outerR)),
                            .init(color: .clear, location: 1.0),
                        ] : [
                            .init(color: .clear, location: max(0, (r - 96) / outerR)),
                            .init(color: Color(red: 0.50, green: 0.38, blue: 0.94).opacity(0.20 * fade), location: max(0, (r - 36) / outerR)),
                            .init(color: Color(red: 0.96, green: 0.42, blue: 0.68).opacity(0.54 * fade), location: max(0, (r - 8) / outerR)),
                            .init(color: Color.white.opacity(0.72 * fade), location: min(0.99, r / outerR)),
                            .init(color: Color(red: 0.42, green: 0.54, blue: 1.0).opacity(0.26 * fade), location: min(0.996, (r + 14) / outerR)),
                            .init(color: .clear, location: 1.0),
                        ]

                        let rect = CGRect(origin: .zero, size: size)
                        context.fill(
                            Path(rect),
                            with: .radialGradient(Gradient(stops: stops), center: origin, startRadius: 0, endRadius: outerR)
                        )

                        func organicWavePath(radius: CGFloat, phase: Double) -> Path {
                            var p = Path()
                            let steps = 96
                            let swell = min(30.0, Double(radius) * 0.08 + 10.0) * fade
                            for i in 0...steps {
                                let a: Double = Double(i) / Double(steps) * .pi * 2.0
                                let s1: Double = sin(2.0 * a + phase * 2.8)
                                let s2: Double = sin(3.0 * a - phase * 3.5 + 1.6)
                                let s3: Double = sin(5.0 * a + phase * 4.4 + 0.8)
                                let harm: Double = 0.46 * s1 + 0.30 * s2 + 0.24 * s3
                                let rr = max(CGFloat(2.0), radius + CGFloat(swell * harm))
                                let cx: Double = cos(a)
                                let sy: Double = sin(a)
                                let pt = CGPoint(x: origin.x + CGFloat(cx) * rr, y: origin.y + CGFloat(sy) * rr)
                                if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                            }
                            p.closeSubpath()
                            return p
                        }

                        let ring = organicWavePath(radius: r, phase: elapsed)
                        context.stroke(ring, with: .color(.white.opacity(0.84 * fade)), lineWidth: 2.2)

                        if r > 22 {
                            let echo = organicWavePath(radius: r - 16, phase: elapsed - 0.14)
                            let echoColor = toLight
                                ? Color(red: 0.56, green: 0.84, blue: 1.0).opacity(0.40 * fade)
                                : Color(red: 0.96, green: 0.48, blue: 0.72).opacity(0.42 * fade)
                            context.stroke(echo, with: .color(echoColor), lineWidth: 1.3)
                        }
                    }
                    .allowsHitTesting(false)
                }
            }
            .allowsHitTesting(false)
        }
    }
}
