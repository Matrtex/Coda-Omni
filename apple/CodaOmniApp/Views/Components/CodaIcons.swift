// Apple 全端 iOS 纯色实心 + 细微银盐颗粒噪点矢量图标体系、官方平台真实 Logo 与径向水光波纹层。

import ImageIO
import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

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

/// 动态音乐平台图标视图：优先加载插件下发的本地/远程图标，缺省使用插件品牌色与单字徽标。
struct PlatformLogoView: View {
    let sourceId: String
    let name: String
    var iconUrl: String? = nil
    var brandColorHex: String? = nil
    var glyph: String? = nil
    var size: CGFloat = 34
    var radius: CGFloat = 8

    @State private var loadedImage: CGImage?

    private var badgeColor: Color {
        Self.parseHexColor(brandColorHex) ?? Color.accentColor.opacity(0.85)
    }

    private var badgeGlyph: String {
        if let glyph, !glyph.isEmpty { return String(glyph.prefix(1)) }
        let src = name.isEmpty ? sourceId : name
        return String(src.prefix(1)).uppercased()
    }

    var body: some View {
        Group {
            if let cgImg = loadedImage {
                Image(decorative: cgImg, scale: 1.0)
                    .resizable()
                    .aspectRatio(contentMode: .fill)
                    .frame(width: size, height: size)
                    .clipShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            } else {
                ZStack {
                    RoundedRectangle(cornerRadius: radius, style: .continuous)
                        .fill(badgeColor)
                    Text(badgeGlyph)
                        .font(.system(size: max(11, size * 0.44), weight: .bold))
                        .foregroundColor(.white)
                }
                .codaIconFilmGrain(opacity: 0.14)
                .frame(width: size, height: size)
            }
        }
        .task(id: iconUrl ?? "") {
            guard let iconUrl, !iconUrl.isEmpty else {
                loadedImage = nil
                return
            }
            if let data = await MediaArtworkFetcher.fetchData(from: iconUrl),
               let src = CGImageSourceCreateWithData(data as CFData, nil),
               let img = CGImageSourceCreateImageAtIndex(src, 0, nil) {
                loadedImage = img
            }
        }
    }

    private static func parseHexColor(_ raw: String?) -> Color? {
        guard let raw else { return nil }
        let clean = raw.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "#", with: "")
        guard clean.count == 6, let value = UInt64(clean, radix: 16) else { return nil }
        let r = Double((value >> 16) & 0xFF) / 255.0
        let g = Double((value >> 8) & 0xFF) / 255.0
        let b = Double(value & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }
}

/// Apple 1:1 复刻 Windows PC 端双缓冲零闪屏液态玻璃主题折射波：锁旧帧 + 2/3 阶切比雪夫 5 瓣不规则波前渐进揭露新主题。
enum ThemeWindowSnapshotter {
    @MainActor
    static func captureKeyWindow() -> CGImage? {
        #if canImport(UIKit)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? scenes.first?.windows.first else {
            return nil
        }
        let renderer = UIGraphicsImageRenderer(bounds: window.bounds)
        let img = renderer.image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: false)
        }
        return img.cgImage
        #elseif canImport(AppKit)
        guard let contentView = NSApp.keyWindow?.contentView,
              let rep = contentView.bitmapImageRepForCachingDisplay(in: contentView.bounds) else {
            return nil
        }
        contentView.cacheDisplay(in: contentView.bounds, to: rep)
        return rep.cgImage
        #else
        return nil
        #endif
    }
}

struct ThemeWaveRippleOverlay: View {
    let triggerDate: Date?
    let origin: CGPoint
    let toLight: Bool
    let oldSnapshot: CGImage?
    let onFinished: () -> Void

    private let duration: TimeInterval = 0.78

    var body: some View {
        if let start = triggerDate {
            TimelineView(.animation) { timeline in
                let elapsed = timeline.date.timeIntervalSince(start)
                if elapsed >= 0 && elapsed < duration {
                    let k = min(max(elapsed / duration, 0), 1)
                    let ease = 1.0 - pow(1.0 - k, 2.45)
                    let fade = pow(1.0 - k, 0.62) * min(1.0, k * 14.0 + 0.35)
                    let a2 = elapsed * 2.8 + 0.55
                    let a3 = elapsed * 3.6 + 1.65

                    Canvas { context, size in
                        let maxR = CGFloat(max(
                            hypot(Double(origin.x), Double(origin.y)),
                            hypot(Double(size.width - origin.x), Double(origin.y)),
                            hypot(Double(origin.x), Double(size.height - origin.y)),
                            hypot(Double(size.width - origin.x), Double(size.height - origin.y))
                        )) + 150
                        let r = max(2, maxR * CGFloat(ease))
                        let swell: Double = 52.0

                        func chebyshevWavePath(baseRadius: CGFloat) -> Path {
                            var p = Path()
                            let steps = 96
                            for i in 0...steps {
                                let theta = Double(i) / Double(steps) * .pi * 2.0
                                let c = cos(theta)
                                let s = sin(theta)
                                let cc = c * c
                                let ss = s * s
                                let org = (cc - ss) * (0.56 * swell * cos(a2))
                                    + (2.0 * c * s) * (0.56 * swell * sin(a2))
                                    + (c * (4.0 * cc - 3.0)) * (0.44 * swell * cos(a3))
                                    + (s * (3.0 - 4.0 * ss)) * (-0.44 * swell * sin(a3))
                                let rr = max(CGFloat(2.0), baseRadius - CGFloat(org))
                                let pt = CGPoint(x: origin.x + CGFloat(c) * rr, y: origin.y + CGFloat(s) * rr)
                                if i == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
                            }
                            p.closeSubpath()
                            return p
                        }

                        let wavePath = chebyshevWavePath(baseRadius: r)
                        let rect = CGRect(origin: .zero, size: size)

                        // 在波前之外精确锁住旧主题快照，波前扫过之处渐进揭露下方真实新主题（与 Windows 端 1:1 对齐）
                        if let oldSnapshot {
                            var outside = Path(rect)
                            outside.addPath(wavePath)
                            context.drawLayer { layerCtx in
                                layerCtx.clip(to: outside, style: FillStyle(eoFill: true))
                                layerCtx.draw(Image(decorative: oldSnapshot, scale: 1.0), in: rect)
                            }
                        }

                        // 液态玻璃厚透镜弯月光晕、双层折射回响与虹彩色散边
                        let outerR = r + 76
                        let tint = toLight
                            ? Color(red: 0.42, green: 0.80, blue: 1.00)
                            : Color(red: 0.92, green: 0.42, blue: 0.78)
                        let stops: [Gradient.Stop] = [
                            .init(color: .clear, location: max(0, (r - 96) / outerR)),
                            .init(color: tint.opacity(0.42 * fade), location: max(0, (r - 36) / outerR)),
                            .init(color: Color.white.opacity(0.74 * fade), location: min(0.99, r / outerR)),
                            .init(color: tint.opacity(0.24 * fade), location: min(0.996, (r + 18) / outerR)),
                            .init(color: .clear, location: 1.0),
                        ]
                        context.fill(
                            Path(rect),
                            with: .radialGradient(Gradient(stops: stops), center: origin, startRadius: 0, endRadius: outerR)
                        )
                        context.stroke(wavePath, with: .color(.white.opacity(0.84 * fade)), lineWidth: 2.4)

                        if r > 32 {
                            let echoPath = chebyshevWavePath(baseRadius: r - 38)
                            context.stroke(echoPath, with: .color(tint.opacity(0.48 * fade)), lineWidth: 1.6)
                        }
                    }
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                } else {
                    Color.clear
                        .allowsHitTesting(false)
                        .onAppear { onFinished() }
                }
            }
            .ignoresSafeArea()
            .allowsHitTesting(false)
        }
    }
}
