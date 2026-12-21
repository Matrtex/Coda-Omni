// Apple 全端 1:1 极清液态玻璃光学表面（OS 26 原生 .glassEffect + OS 15–18 低不透明度微边与指针聚光灯）与无拇指细轨进度条。

import SwiftUI

struct CodaGlassSurface<S: Shape>: ViewModifier {
    @Environment(\.colorScheme) private var colorScheme
    let shape: S
    let interactive: Bool
    let isOverlay: Bool

    @State private var hoverPoint: CGPoint?
    @State private var isHovering = false

    func body(content: Content) -> some View {
        let dark = isOverlay || colorScheme == .dark
        let shadowColor = Color.black.opacity(dark ? 0.22 : 0.09)

        #if compiler(>=6.2)
        if #available(iOS 26.0, macOS 26.0, *) {
            content
                .glassEffect(interactive ? .clear.interactive() : .clear, in: shape)
                .shadow(color: shadowColor, radius: 14, y: 5)
        } else {
            legacyGlass(content, dark: dark, shadowColor: shadowColor)
        }
        #else
        legacyGlass(content, dark: dark, shadowColor: shadowColor)
        #endif
    }

    @ViewBuilder
    private func legacyGlass(_ content: Content, dark: Bool, shadowColor: Color) -> some View {
        let faceOpacity = dark ? 0.12 : 0.10
        let edgeHighlight = dark ? 0.30 : 0.56
        let edgeMid = dark ? 0.05 : 0.10
        let edgeEcho = dark ? 0.16 : 0.28

        let layered = content
            .background {
                ZStack {
                    Color.clear.background(.ultraThinMaterial, in: shape)

                    shape.fill((dark ? Color.black : Color.white).opacity(faceOpacity))

                    shape.fill(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(dark ? 0.07 : 0.18),
                                Color.white.opacity(0.01),
                                Color.black.opacity(dark ? 0.06 : 0.02),
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )

                    if interactive, isHovering, let pt = hoverPoint {
                        GeometryReader { proxy in
                            let w = max(proxy.size.width, 1)
                            let h = max(proxy.size.height, 1)
                            let radius = max(44, min(max(w, h), 240) * 0.55)
                            let center = UnitPoint(x: pt.x / w, y: pt.y / h)
                            ZStack {
                                shape.fill(
                                    RadialGradient(
                                        colors: [Color.white.opacity(dark ? 0.15 : 0.28), Color.clear],
                                        center: center,
                                        startRadius: 0,
                                        endRadius: radius
                                    )
                                )
                                shape.stroke(
                                    RadialGradient(
                                        colors: [Color.white.opacity(dark ? 0.52 : 0.86), Color.clear],
                                        center: center,
                                        startRadius: 0,
                                        endRadius: radius * 1.1
                                    ),
                                    lineWidth: 1.3
                                )
                                .clipShape(shape)
                            }
                        }
                    }

                    // 1pt 极细方向性菲涅尔微边（完全内收裁剪，避免厚重白框感）
                    shape.stroke(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(edgeHighlight),
                                Color.white.opacity(edgeMid),
                                Color.white.opacity(edgeEcho),
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        ),
                        lineWidth: 1
                    )
                    .clipShape(shape)
                }
                .allowsHitTesting(false)
            }
            .clipShape(shape)
            .shadow(color: shadowColor, radius: 12, y: 4)

        #if os(macOS)
        if interactive {
            layered.onContinuousHover { phase in
                switch phase {
                case .active(let location):
                    hoverPoint = location
                    if !isHovering { isHovering = true }
                case .ended:
                    isHovering = false
                }
            }
        } else {
            layered
        }
        #else
        layered
        #endif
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

    var body: some View {
        ZStack {
            Color(red: 0.065, green: 0.068, blue: 0.082)

            if isLowMemory {
                LinearGradient(
                    colors: [
                        palette.primary.opacity(hasArtwork ? 0.52 : 0.22),
                        palette.secondary.opacity(hasArtwork ? 0.42 : 0.16),
                        Color(red: 0.065, green: 0.068, blue: 0.082),
                    ],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                )
            } else {
                GeometryReader { geo in
                    let side = max(geo.size.width, geo.size.height)
                    ZStack {
                        Circle()
                            .fill(palette.primary.opacity(hasArtwork ? 0.62 : 0.24))
                            .frame(width: side * 0.92, height: side * 0.92)
                            .offset(x: -side * 0.24, y: -side * 0.24)
                            .blur(radius: 105)

                        Circle()
                            .fill(palette.secondary.opacity(hasArtwork ? 0.56 : 0.2))
                            .frame(width: side * 0.86, height: side * 0.86)
                            .offset(x: side * 0.24, y: side * 0.24)
                            .blur(radius: 110)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                RadialGradient(
                    colors: [Color.black.opacity(0.14), Color.black.opacity(0.56)],
                    center: .center,
                    startRadius: 40,
                    endRadius: 560
                )
            }
        }
        .ignoresSafeArea()
    }
}

/// 1:1 极简无粗点细轨进度条（静止态 4pt 细轨无拇指块，拖拽时轻盈加粗响应）。
struct FluidScrubberBar: View {
    let progress: Double
    let onScrubChanged: (Double) -> Void
    let onScrubEnded: (Double) -> Void

    @State private var isDragging = false
    @State private var dragFraction: Double = 0

    private var displayedFraction: Double {
        let raw = isDragging ? dragFraction : progress
        return min(max(raw, 0.0), 1.0)
    }

    var body: some View {
        GeometryReader { geo in
            let trackH: CGFloat = isDragging ? 7 : 4.5
            let fillW = max(trackH, geo.size.width * CGFloat(displayedFraction))

            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Color.white.opacity(0.24))
                    .frame(height: trackH)

                Capsule()
                    .fill(Color.white.opacity(isDragging ? 1.0 : 0.9))
                    .frame(width: fillW, height: trackH)
            }
            .frame(maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { value in
                        let frac = min(max(Double(value.location.x / max(geo.size.width, 1)), 0.0), 1.0)
                        isDragging = true
                        dragFraction = frac
                        onScrubChanged(frac)
                    }
                    .onEnded { value in
                        let frac = min(max(Double(value.location.x / max(geo.size.width, 1)), 0.0), 1.0)
                        isDragging = false
                        dragFraction = frac
                        onScrubEnded(frac)
                    }
            )
            .animation(.easeOut(duration: 0.14), value: isDragging)
        }
        .frame(height: 20)
    }
}

struct CodaBrandMarkView: View {
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let bg = colorScheme == .light ? Color(red: 0.96, green: 0.965, blue: 0.98) : Color(red: 0.12, green: 0.125, blue: 0.15)
        let ink = colorScheme == .light ? Color(red: 0.1, green: 0.11, blue: 0.14) : Color(red: 0.96, green: 0.965, blue: 0.98)

        ZStack {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(bg)
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .stroke(ink.opacity(0.12), lineWidth: 0.7)
                )

            Circle()
                .trim(from: 0.13, to: 0.87)
                .stroke(ink, style: StrokeStyle(lineWidth: 2.2, lineCap: .round))
                .frame(width: 17, height: 17)

            HStack(spacing: 1.5) {
                Capsule().fill(ink).frame(width: 1.6, height: 5.0)
                Capsule().fill(ink).frame(width: 1.6, height: 9.8)
                Capsule().fill(ink).frame(width: 1.6, height: 7.2)
                Capsule().fill(ink).frame(width: 1.5, height: 4.4)
            }
            .rotationEffect(.degrees(-11))

            Circle()
                .fill(Color(red: 0.98, green: 0.18, blue: 0.28))
                .frame(width: 3.6, height: 3.6)
                .offset(x: 8.5, y: -1)
        }
        .frame(width: 30, height: 30)
    }
}
