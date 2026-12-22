// Apple 全端深浅双套单一液态玻璃光学基准（CodaLiquidGlassSpec）、iOS 26 原生 .glassEffect、水珠进度条与真实用户头像组件。

import ImageIO
import SwiftUI

/// 全应用唯一深浅双套液态玻璃与纯净中性色板基准：严禁组件维护独立玻璃常量。
struct CodaLiquidGlassSpec {
    let isDark: Bool
    let pageBg: Color
    let sidebarBg: Color
    let accentColor: Color
    let accentForegroundInk: Color
    let primaryInk: Color
    let secondaryInk: Color
    let cardBg: Color
    let chipBg: Color
    let inputBg: Color
    let hairline: Color
    let glassFaceTop: Color
    let glassFaceBottom: Color
    let sheenTop: Color
    let sheenBottom: Color
    let edgeTop: Color
    let edgeMid: Color
    let edgeBottom: Color
    let edgeLineWidth: CGFloat
    let shadowColor: Color
    let shadowRadius: CGFloat
    let shadowY: CGFloat

    /// 深色模式唯一基准（1:1 对齐 Windows DarkSpec：黑曜石画布 #0B0B0D、烟熏黑曜石实景磨砂 #720B0B0E、0.6pt #15FFFFFF 细边）。
    static let dark = CodaLiquidGlassSpec(
        isDark: true,
        pageBg: Color(red: 0.043, green: 0.043, blue: 0.051),
        sidebarBg: Color(red: 0.055, green: 0.055, blue: 0.063),
        accentColor: Color(red: 0.95, green: 0.955, blue: 0.97),
        accentForegroundInk: Color(red: 0.06, green: 0.062, blue: 0.075),
        primaryInk: Color(red: 0.965, green: 0.969, blue: 0.98),
        secondaryInk: Color.white.opacity(0.65),
        cardBg: Color.white.opacity(0.055),
        chipBg: Color.white.opacity(0.11),
        inputBg: Color.white.opacity(0.09),
        hairline: Color.white.opacity(0.08),
        glassFaceTop: Color(red: 0.043, green: 0.043, blue: 0.055).opacity(0.45),
        glassFaceBottom: Color(red: 0.043, green: 0.043, blue: 0.055).opacity(0.45),
        sheenTop: Color.white.opacity(0.03),
        sheenBottom: Color.black.opacity(0.024),
        edgeTop: Color.white.opacity(0.085),
        edgeMid: Color.white.opacity(0.04),
        edgeBottom: Color.white.opacity(0.032),
        edgeLineWidth: 0.6,
        shadowColor: Color.black.opacity(0.52),
        shadowRadius: 20,
        shadowY: 8
    )

    /// 浅色模式唯一基准（1:1 对齐 Windows LightSpec：瓷白画布 #FAFAFB、中性银白霜雾 #F1F2F4 均匀透彩、零顶面白带/零黑边）。
    static let light = CodaLiquidGlassSpec(
        isDark: false,
        pageBg: Color(red: 0.98, green: 0.98, blue: 0.984),
        sidebarBg: Color(red: 0.953, green: 0.953, blue: 0.961),
        accentColor: Color(red: 0.08, green: 0.085, blue: 0.10),
        accentForegroundInk: Color.white,
        primaryInk: Color(red: 0.08, green: 0.085, blue: 0.10),
        secondaryInk: Color(red: 0.38, green: 0.40, blue: 0.45),
        cardBg: Color.black.opacity(0.035),
        chipBg: Color.black.opacity(0.06),
        inputBg: Color.black.opacity(0.048),
        hairline: Color.black.opacity(0.07),
        glassFaceTop: Color(red: 0.945, green: 0.948, blue: 0.955).opacity(0.46),
        glassFaceBottom: Color(red: 0.945, green: 0.948, blue: 0.955).opacity(0.42),
        sheenTop: Color.clear,
        sheenBottom: Color.clear,
        edgeTop: Color.black.opacity(0.045),
        edgeMid: Color.black.opacity(0.035),
        edgeBottom: Color.black.opacity(0.045),
        edgeLineWidth: 0.6,
        shadowColor: Color.black.opacity(0.13),
        shadowRadius: 16,
        shadowY: 4.5
    )

    static func resolved(isDark: Bool) -> CodaLiquidGlassSpec {
        isDark ? .dark : .light
    }

    static func resolved(for colorScheme: ColorScheme) -> CodaLiquidGlassSpec {
        colorScheme == .dark ? .dark : .light
    }
}

struct CodaGlassSurface<S: Shape>: ViewModifier {
    @Environment(\.colorScheme) private var colorScheme
    let shape: S
    let interactive: Bool
    let isOverlay: Bool

    func body(content: Content) -> some View {
        let dark = isOverlay || colorScheme == .dark
        let spec = CodaLiquidGlassSpec.resolved(isDark: dark)

        #if compiler(>=6.2)
        if #available(iOS 26.0, macOS 26.0, *) {
            content
                .glassEffect(interactive ? .regular.interactive() : .regular, in: shape)
                .shadow(color: spec.shadowColor, radius: spec.shadowRadius, y: spec.shadowY)
        } else {
            legacyGlass(content, spec: spec)
        }
        #else
        legacyGlass(content, spec: spec)
        #endif
    }

    @ViewBuilder
    private func legacyGlass(_ content: Content, spec: CodaLiquidGlassSpec) -> some View {
        content
            .background {
                ZStack {
                    Color.clear.background(.ultraThinMaterial, in: shape)

                    shape.fill(
                        LinearGradient(
                            colors: [spec.glassFaceTop, spec.glassFaceBottom],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )

                    shape.fill(
                        LinearGradient(
                            colors: [spec.sheenTop, Color.clear, spec.sheenBottom],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )

                    // 统一纯白方向性晶光微边（浅色彻底零黑边，深色维持 0.14 极隐暗晶细边）
                    shape.stroke(
                        LinearGradient(
                            colors: [spec.edgeTop, spec.edgeMid, spec.edgeBottom],
                            startPoint: .top,
                            endPoint: .bottom
                        ),
                        lineWidth: spec.edgeLineWidth
                    )
                    .clipShape(shape)
                }
                .allowsHitTesting(false)
            }
            .clipShape(shape)
            .shadow(color: spec.shadowColor, radius: spec.shadowRadius, y: spec.shadowY)
    }
}

/// Apple 全端统一 iOS G² 连续圆角（Squircle）形状封装，确保所有卡片、搜索栏与弹窗采用 `.continuous` 曲率过渡。
struct IosSquircleShape: InsettableShape {
    let radius: CGFloat
    var insetAmount: CGFloat = 0

    func path(in rect: CGRect) -> Path {
        RoundedRectangle(cornerRadius: max(0, radius - insetAmount), style: .continuous)
            .path(in: rect.insetBy(dx: insetAmount, dy: insetAmount))
    }

    func inset(by amount: CGFloat) -> IosSquircleShape {
        var copy = self
        copy.insetAmount += amount
        return copy
    }
}

extension View {
    func codaLiquidGlass<S: Shape>(
        in shape: S,
        interactive: Bool = false,
        isOverlay: Bool = false
    ) -> some View {
        modifier(CodaGlassSurface(shape: shape, interactive: interactive, isOverlay: isOverlay))
    }

    @ViewBuilder
    func codaDisableSystemFocusRing() -> some View {
        if #available(iOS 17.0, macOS 14.0, *) {
            self.focusEffectDisabled()
        } else {
            self
        }
    }
}

struct LiquidGlassButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 1.045 : 1.0)
            .animation(.spring(response: 0.24, dampingFraction: 0.64), value: configuration.isPressed)
    }
}

struct FluidAmbientBackground: View {
    let palette: ArtworkFluidPalette
    let isLowMemory: Bool
    let hasArtwork: Bool
    var artworkUrl: String? = nil

    var body: some View {
        let isBright = palette.luminance >= 0.62
        ZStack {
            Color(red: 0.063, green: 0.070, blue: 0.102)

            if isLowMemory {
                LinearGradient(
                    colors: [
                        palette.primary.opacity(hasArtwork ? 0.62 : 0.24),
                        palette.secondary.opacity(hasArtwork ? 0.52 : 0.18),
                        Color(red: 0.063, green: 0.070, blue: 0.102),
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
            } else {
                if let urlStr = artworkUrl, let url = URL(string: urlStr) {
                    // 第一层：拉伸铺满保留封面全部四角色彩（防竖屏裁切变单色）+ 高饱和 38pt 柔润虚化
                    AsyncImage(url: url) { phase in
                        if case .success(let image) = phase {
                            ZStack {
                                image
                                    .resizable()
                                    .scaleEffect(1.14)
                                    .saturation(1.62)
                                    .blur(radius: 38)
                                    .opacity(0.86)

                                // 第二层：Windows 终版旋转错位流光云团层
                                image
                                    .resizable()
                                    .scaleEffect(x: 1.65, y: 1.55)
                                    .rotationEffect(.degrees(-16))
                                    .offset(x: 34, y: -26)
                                    .saturation(1.85)
                                    .blur(radius: 56)
                                    .opacity(0.48)
                            }
                        }
                    }
                    .allowsHitTesting(false)
                }

                // 第三层：四象限鲜活主辅色流光云团，凸显多彩封面所有层次
                GeometryReader { geo in
                    let side = max(geo.size.width, geo.size.height)
                    ZStack {
                        Circle()
                            .fill(palette.primary.opacity(hasArtwork ? 0.48 : 0.28))
                            .frame(width: side * 0.72, height: side * 0.72)
                            .offset(x: -side * 0.26, y: -side * 0.30)
                            .blur(radius: 95)

                        Circle()
                            .fill(palette.secondary.opacity(hasArtwork ? 0.56 : 0.24))
                            .frame(width: side * 0.70, height: side * 0.70)
                            .offset(x: side * 0.28, y: -side * 0.16)
                            .blur(radius: 95)

                        Circle()
                            .fill(palette.accent.opacity(hasArtwork ? 0.42 : 0.20))
                            .frame(width: side * 0.68, height: side * 0.68)
                            .offset(x: -side * 0.24, y: side * 0.28)
                            .blur(radius: 100)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                // 第四层：Windows 对角通透柔光暗幕
                LinearGradient(
                    stops: [
                        .init(color: Color(red: 0.067, green: 0.075, blue: 0.110).opacity(isBright ? 0.37 : 0.18), location: 0.0),
                        .init(color: Color(red: 0.059, green: 0.067, blue: 0.102).opacity(isBright ? 0.46 : 0.27), location: 0.5),
                        .init(color: Color(red: 0.043, green: 0.051, blue: 0.078).opacity(isBright ? 0.56 : 0.42), location: 1.0),
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )

                // 第五层：细腻胶片微颗粒（对齐 Windows 0.044，消除渐变色带）
                Canvas { context, size in
                    var state: UInt32 = 0x5A17C93D
                    let step: CGFloat = 5
                    var y: CGFloat = 0
                    while y < size.height {
                        var x: CGFloat = 0
                        while x < size.width {
                            state ^= state << 13
                            state ^= state >> 17
                            state ^= state << 5
                            if (state & 0x7) == 0 {
                                let light = (state & 0x8) != 0
                                let rect = CGRect(x: x, y: y, width: 1.4, height: 1.4)
                                context.fill(
                                    Path(rect),
                                    with: .color(light ? Color.white.opacity(0.044) : Color.black.opacity(0.034))
                                )
                            }
                            x += step
                        }
                        y += step
                    }
                }
                .allowsHitTesting(false)
            }
        }
        .ignoresSafeArea()
    }
}

/// 可拖拽 iOS 26 液态玻璃水珠进度条：静息纯简细轨，按住拖拽时轨道平滑加粗并浮现晶透液态玻璃水珠胶囊随指滑动。
struct FluidScrubberBar: View {
    let progress: Double
    let onScrubChanged: (Double) -> Void
    let onScrubEnded: (Double) -> Void

    @State private var isDragging = false
    @State private var isHovering = false
    @State private var dragFraction: Double = 0
    @State private var lastDragX: CGFloat?
    @State private var stretchX: CGFloat = 1.0
    @State private var squashY: CGFloat = 1.0

    private var displayedFraction: Double {
        let raw = isDragging ? dragFraction : progress
        return min(max(raw, 0.0), 1.0)
    }

    var body: some View {
        GeometryReader { geo in
            let width = max(geo.size.width, 1)
            let trackH: CGFloat = isDragging ? 7.5 : (isHovering ? 5.5 : 4.5)
            let fillW = max(trackH, width * CGFloat(displayedFraction))
            let dropletW: CGFloat = 24
            let dropletH: CGFloat = 14
            let dropletX = min(max(fillW - dropletW * 0.5, -2), max(-2, width - dropletW + 2))
            let dropletOpacity: Double = isDragging ? 1.0 : (isHovering ? 0.78 : 0.0)
            let dropletScaleX: CGFloat = isDragging ? stretchX : (isHovering ? 0.62 : 0.42)
            let dropletScaleY: CGFloat = isDragging ? squashY : (isHovering ? 0.72 : 0.42)

            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Color.white.opacity(0.24))
                    .frame(height: trackH)

                Capsule()
                    .fill(Color.white.opacity(isDragging ? 1.0 : 0.90))
                    .frame(width: fillW, height: trackH)

                // iOS 26 晶透液态玻璃滑动水珠胶囊（复用统一 codaLiquidGlass，零黑边）
                ZStack {
                    Capsule()
                        .fill(Color.white.opacity(0.22))
                    Capsule()
                        .fill(
                            LinearGradient(
                                colors: [Color.white.opacity(0.56), Color.clear],
                                startPoint: .top,
                                endPoint: .bottom
                            )
                        )
                        .padding(.horizontal, 3)
                        .padding(.top, 1.4)
                        .padding(.bottom, 7.5)
                }
                .frame(width: dropletW, height: dropletH)
                .codaLiquidGlass(in: Capsule(), interactive: true)
                .scaleEffect(x: dropletScaleX, y: dropletScaleY)
                .opacity(dropletOpacity)
                .offset(x: dropletX)
                .allowsHitTesting(false)
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .onHover { hovering in
                withAnimation(.spring(response: 0.24, dampingFraction: 0.76)) {
                    isHovering = hovering
                }
            }
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { value in
                        let frac = min(max(Double(value.location.x / width), 0.0), 1.0)
                        let velocity = lastDragX.map { abs(value.location.x - $0) } ?? 0
                        lastDragX = value.location.x
                        isDragging = true
                        dragFraction = frac
                        stretchX = 1.0 + min(velocity * 0.012, 0.16)
                        squashY = 1.0 - min(velocity * 0.006, 0.09)
                        onScrubChanged(frac)
                    }
                    .onEnded { value in
                        let frac = min(max(Double(value.location.x / width), 0.0), 1.0)
                        lastDragX = nil
                        isDragging = false
                        dragFraction = frac
                        stretchX = 1.0
                        squashY = 1.0
                        onScrubEnded(frac)
                    }
            )
            .animation(.spring(response: 0.24, dampingFraction: 0.70), value: isDragging)
        }
        .frame(height: 24)
    }
}

/// 真实用户圆形头像视图：优先加载远程 HTTPS 头像，空缺或加载中平滑回退为高对比首字或账户图标。
struct UserAvatarCircleView: View {
    let avatarUrl: String?
    let fallbackText: String
    var size: CGFloat = 22
    var chipBg: Color = Color.white.opacity(0.14)
    var inkColor: Color = .white

    private var initialGlyph: String {
        let trimmed = fallbackText.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? "" : String(trimmed.prefix(1)).uppercased()
    }

    var body: some View {
        ZStack {
            Circle().fill(chipBg)

            if initialGlyph.isEmpty {
                Image(systemName: "person.fill")
                    .font(.system(size: max(9, size * 0.44), weight: .semibold))
                    .foregroundColor(inkColor.opacity(0.84))
            } else {
                Text(initialGlyph)
                    .font(.system(size: max(10, size * 0.44), weight: .semibold))
                    .foregroundColor(inkColor.opacity(0.90))
            }

            if let str = avatarUrl, let url = URL(string: str) {
                if url.isFileURL, let cgImg = loadLocalAvatarCGImage(url: url) {
                    Image(decorative: cgImg, scale: 1.0)
                        .resizable()
                        .scaledToFill()
                } else {
                    AsyncImage(url: url) { phase in
                        if case .success(let image) = phase {
                            image
                                .resizable()
                                .scaledToFill()
                        }
                    }
                }
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
    }

    private func loadLocalAvatarCGImage(url: URL) -> CGImage? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(src, 0, nil)
    }
}

struct CodaBrandMarkView: View {
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let isLight = colorScheme == .light
        let spec = CodaLiquidGlassSpec.resolved(for: colorScheme)
        let bg = isLight ? spec.pageBg : spec.sidebarBg
        let stroke = isLight ? Color.black.opacity(0.08) : Color.white.opacity(0.14)
        let leftInk = spec.primaryInk
        let rightInk = isLight ? Color(red: 0.435, green: 0.455, blue: 0.502) : Color(red: 0.62, green: 0.64, blue: 0.682)

        ZStack {
            IosSquircleShape(radius: 8)
                .fill(bg)
                .overlay(
                    IosSquircleShape(radius: 8)
                        .stroke(stroke, lineWidth: 0.7)
                )

            // 02 · 破界飞跃双音（双阶铂银纯矢量，基于 256×256 画布等比映射）
            GeometryReader { geo in
                let scale = min(geo.size.width, geo.size.height) / 256.0
                let pt: (CGFloat, CGFloat) -> CGPoint = { x, y in
                    CGPoint(x: (x + 6.0) * scale, y: (y + 6.0) * scale)
                }

                Path { p in
                    p.move(to: pt(188.5, 64.5))
                    p.addCurve(to: pt(171.0, 50.1), control1: pt(188.5, 55.2), control2: pt(180.1, 48.2))
                    p.addLine(to: pt(106.2, 63.2))
                    p.addCurve(to: pt(92.8, 79.7), control1: pt(98.3, 64.8), control2: pt(92.8, 71.7))
                    p.addCurve(to: pt(108.1, 92.1), control1: pt(92.8, 87.8), control2: pt(100.1, 93.7))
                    p.addLine(to: pt(166.5, 80.2))
                    p.addCurve(to: pt(172.7, 85.3), control1: pt(169.8, 79.5), control2: pt(172.7, 82.0))
                    p.addLine(to: pt(172.7, 134.8))
                    p.addCurve(to: pt(154.5, 131.6), control1: pt(167.8, 131.6), control2: pt(161.3, 130.3))
                    p.addCurve(to: pt(131.8, 159.2), control1: pt(139.9, 134.4), control2: pt(129.6, 146.6))
                    p.addCurve(to: pt(162.5, 177.3), control1: pt(134.0, 171.8), control2: pt(147.7, 180.0))
                    p.addCurve(to: pt(188.5, 149.2), control1: pt(177.6, 174.5), control2: pt(188.5, 162.2))
                    p.closeSubpath()
                }
                .fill(rightInk)
                .codaIconFilmGrain(opacity: 0.16)

                Path { p in
                    p.move(to: pt(92.3, 114.2))
                    p.addCurve(to: pt(100.2, 106.3), control1: pt(92.3, 109.8), control2: pt(95.8, 106.3))
                    p.addCurve(to: pt(108.1, 114.2), control1: pt(104.6, 106.3), control2: pt(108.1, 109.8))
                    p.addLine(to: pt(108.1, 165.4))
                    p.addCurve(to: pt(82.2, 193.5), control1: pt(108.1, 178.4), control2: pt(97.3, 190.7))
                    p.addCurve(to: pt(51.5, 175.4), control1: pt(67.4, 196.2), control2: pt(53.7, 188.0))
                    p.addCurve(to: pt(74.2, 147.8), control1: pt(49.3, 162.8), control2: pt(59.6, 150.6))
                    p.addCurve(to: pt(92.3, 151.0), control1: pt(80.9, 146.5), control2: pt(87.4, 147.8))
                    p.closeSubpath()
                }
                .fill(leftInk)
                .codaIconFilmGrain(opacity: 0.18)
            }
        }
        .frame(width: 30, height: 30)
    }
}
