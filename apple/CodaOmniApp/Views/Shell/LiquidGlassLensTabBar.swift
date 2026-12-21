// Apple 原生干净室液态玻璃悬浮底栏：二阶弹簧物理 + Metal 折射放大镜滑动透镜 + 分离式搜索球（兼容 iOS 15+ / macOS 13+）。

import MetalKit
import QuartzCore
import SwiftUI

struct LiquidGlassTabDescriptor: Identifiable {
    let id: Int
    let title: String
    let icon: CodaIconKind
}

/// 独立干净室二阶阻尼弹簧物理，用于驱动液态透镜滑动与抬升放大。
private struct DampedLensSpring {
    var value: Double
    var velocity: Double = 0
    var target: Double
    var stiffness: Double
    var damping: Double

    mutating func advance(dt: Double) {
        let accel = -stiffness * (value - target) - damping * velocity
        velocity += accel * dt
        value += velocity * dt
    }

    var settled: Bool {
        abs(value - target) < 0.001 && abs(velocity) < 0.001
    }
}

private struct LensShaderUniforms {
    var viewport: SIMD4<Float>      // width, height, scale, itemCount
    var lensRect: SIMD4<Float>      // centerX, centerY, halfW, halfH
    var optical: SIMD4<Float>       // liftAmount, darkMode, accentR, accentG
    var extra: SIMD4<Float>         // accentB, velocityStretch, 0, 0
}

private let cleanRoomLensMetalSource = """
#include <metal_stdlib>
using namespace metal;

struct VertexOut {
    float4 position [[position]];
};

vertex VertexOut lensVertex(uint vid [[vertex_id]]) {
    VertexOut out;
    float2 uv = float2(float((vid << 1) & 2), float(vid & 2));
    out.position = float4(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

struct Uniforms {
    float4 viewport;
    float4 lensRect;
    float4 optical;
    float4 extra;
};

static float capsuleSDF(float2 p, float2 center, float2 halfExtent) {
    float r = min(halfExtent.x, halfExtent.y);
    float2 d = abs(p - center) - (halfExtent - float2(r));
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
}

fragment float4 lensFragment(VertexOut in [[stage_in]], constant Uniforms &u [[buffer(0)]]) {
    float scale = max(u.viewport.z, 1.0);
    float2 pt = in.position.xy / scale;
    float lift = clamp(u.optical.x, 0.0, 1.0);
    float dark = u.optical.y;

    float stretch = clamp(u.extra.y, -0.14, 0.14);
    float2 hs = float2(
        u.lensRect.z * (1.0 + 0.08 * lift + abs(stretch) * 0.65),
        u.lensRect.w * (1.0 + 0.12 * lift - abs(stretch) * 0.32)
    );

    float dist = capsuleSDF(pt, u.lensRect.xy, hs);
    float edgeAA = clamp(0.5 - dist * scale, 0.0, 1.0);

    // 抬升态柔和下投影
    float shadowDist = capsuleSDF(pt - float2(0.0, 4.5 * lift), u.lensRect.xy, hs);
    float shadowMask = (1.0 - smoothstep(-4.0, 12.0, shadowDist)) * lift;
    float shadowAlpha = shadowMask * shadowMask * mix(0.14, 0.24, dark);
    float4 outCol = float4(0.0, 0.0, 0.02, shadowAlpha);

    if (edgeAA > 0.001) {
        // 近似法线用于斜角菲涅尔反光与顶部弯月聚光
        float2 eps = float2(0.8, 0.0);
        float2 grad = float2(
            capsuleSDF(pt + eps.xy, u.lensRect.xy, hs) - capsuleSDF(pt - eps.xy, u.lensRect.xy, hs),
            capsuleSDF(pt + eps.yx, u.lensRect.xy, hs) - capsuleSDF(pt - eps.yx, u.lensRect.xy, hs)
        );
        float gLen = length(grad);
        float2 n = gLen > 1e-4 ? grad / gLen : float2(0.0, -1.0);

        float bevel = clamp(1.0 - (-dist / max(hs.y * 0.72, 1.0)), 0.0, 1.0);
        float bevelPow = bevel * bevel * bevel;

        // 平衡通透液态透镜底面：轻柔水膜反光与克制边缘折射，避免刺眼高光
        float3 baseFill = float3(1.0, 1.0, 1.0);
        float fillAlpha = mix(mix(0.08, 0.07, dark), mix(0.12, 0.11, dark), lift);

        // 顶部柔和弯月聚光与底部微弱焦散
        float topSheen = clamp(-n.y, 0.0, 1.0) * bevel * bevel * mix(0.24, 0.18, dark) * (0.45 + 0.55 * lift);
        float bottomShade = clamp(n.y, 0.0, 1.0) * bevelPow * mix(0.06, 0.11, dark) * lift;

        // 135° 克制菲涅尔高光环 + 极轻微色散
        float rimBand = smoothstep(-1.8, -0.2, dist);
        float directional = pow(abs(dot(n, normalize(float2(-0.58, -0.81)))), 1.8);
        float rimAlpha = rimBand * mix(0.32, 0.26, dark) * (0.38 + 0.62 * directional) * (0.65 + 0.35 * lift);
        float3 prismTint = float3(
            1.0 + 0.07 * (0.35 + 0.65 * lift) * n.x,
            1.0,
            1.0 - 0.07 * (0.35 + 0.65 * lift) * n.x
        );

        float3 rgb = baseFill * fillAlpha + float3(1.0) * topSheen + prismTint * rimAlpha;
        rgb = max(rgb - float3(bottomShade), float3(0.0));
        float alpha = clamp(fillAlpha + topSheen * 0.7 + rimAlpha + bottomShade * 0.5, 0.0, 0.92);

        float4 glassCol = float4(rgb, alpha);
        outCol = mix(outCol, glassCol, edgeAA);
    }

    return clamp(outCol, 0.0, 1.0);
}
"""

@MainActor
private final class CleanRoomLensRenderer: NSObject, MTKViewDelegate {
    let device: MTLDevice?
    private var queue: MTLCommandQueue?
    private var pipeline: MTLRenderPipelineState?
    private weak var metalView: MTKView?

    private var posSpring = DampedLensSpring(value: 0, target: 0, stiffness: 250, damping: 23)
    private var liftSpring = DampedLensSpring(value: 0, target: 0, stiffness: 320, damping: 26)
    private var lastFrameTime: CFTimeInterval = 0
    private var releaseLiftAt: CFTimeInterval?

    var itemCount: Int = 4
    var isDark: Bool = false
    var isInteractiveDrag: Bool = false
    var barWidth: CGFloat = 240
    var barHeight: CGFloat = 54

    override init() {
        self.device = MTLCreateSystemDefaultDevice()
        super.init()
        buildPipeline()
    }

    func attach(_ view: MTKView) {
        metalView = view
    }

    func update(selectedIndex: Int, itemCount: Int, isDark: Bool, size: CGSize) {
        self.itemCount = max(1, itemCount)
        self.isDark = isDark
        self.barWidth = max(size.width, 1)
        self.barHeight = max(size.height, 1)
        if !isInteractiveDrag {
            let target = Double(min(max(selectedIndex, 0), self.itemCount - 1))
            if abs(posSpring.target - target) > 0.01 {
                posSpring.target = target
                liftSpring.target = 0.78
                releaseLiftAt = CACurrentMediaTime() + 0.2
            }
        }
        wake()
    }

    func handleDrag(fraction: Double, active: Bool) {
        isInteractiveDrag = active
        let maxIdx = Double(max(0, itemCount - 1))
        let clamped = min(max(fraction * maxIdx, -0.08), maxIdx + 0.08)
        posSpring.stiffness = active ? 420 : 250
        posSpring.damping = active ? 30 : 23
        posSpring.target = active ? clamped : min(max(clamped.rounded(), 0), maxIdx)
        liftSpring.target = active ? 1.0 : 0.0
        releaseLiftAt = nil
        wake()
    }

    private func wake() {
        guard let v = metalView else { return }
        if v.isPaused {
            lastFrameTime = CACurrentMediaTime()
            v.isPaused = false
        }
    }

    private func buildPipeline() {
        guard let dev = device else { return }
        queue = dev.makeCommandQueue()
        guard let lib = try? dev.makeLibrary(source: cleanRoomLensMetalSource, options: nil) else { return }
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = lib.makeFunction(name: "lensVertex")
        desc.fragmentFunction = lib.makeFunction(name: "lensFragment")
        desc.colorAttachments[0].pixelFormat = .bgra8Unorm
        desc.colorAttachments[0].isBlendingEnabled = true
        desc.colorAttachments[0].sourceRGBBlendFactor = .one
        desc.colorAttachments[0].destinationRGBBlendFactor = .oneMinusSourceAlpha
        desc.colorAttachments[0].sourceAlphaBlendFactor = .one
        desc.colorAttachments[0].destinationAlphaBlendFactor = .oneMinusSourceAlpha
        pipeline = try? dev.makeRenderPipelineState(descriptor: desc)
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
        guard let pipe = pipeline, let q = queue,
              let rpd = view.currentRenderPassDescriptor,
              let drawable = view.currentDrawable else { return }

        let now = CACurrentMediaTime()
        if let rel = releaseLiftAt, now >= rel {
            releaseLiftAt = nil
            liftSpring.target = 0
        }
        let dt = min(max(now - lastFrameTime, 1.0 / 120.0), 0.05)
        lastFrameTime = now

        let subSteps = 4
        let h = dt / Double(subSteps)
        for _ in 0..<subSteps {
            posSpring.advance(dt: h)
            liftSpring.advance(dt: h)
        }

        let count = Float(max(1, itemCount))
        let pad: Float = 5.0
        let cellW = (Float(barWidth) - pad * 2.0) / count
        let cx = pad + cellW * (Float(posSpring.value) + 0.5)
        let cy = Float(barHeight) * 0.5
        let hw = max(cellW * 0.48, 22.0)
        let hh = max((Float(barHeight) - pad * 2.0) * 0.5, 16.0)
        #if os(iOS)
        let scale = Float(view.contentScaleFactor)
        #else
        let scale = Float(view.window?.backingScaleFactor ?? 2.0)
        #endif

        let neutralAccent: Float = isDark ? 0.96 : 0.10
        var uniforms = LensShaderUniforms(
            viewport: SIMD4<Float>(Float(barWidth), Float(barHeight), scale, count),
            lensRect: SIMD4<Float>(cx, cy, hw, hh),
            optical: SIMD4<Float>(Float(liftSpring.value), isDark ? 1.0 : 0.0, neutralAccent, neutralAccent),
            extra: SIMD4<Float>(neutralAccent, Float(posSpring.velocity * 0.015), 0, 0)
        )

        guard let cmd = q.makeCommandBuffer(),
              let enc = cmd.makeRenderCommandEncoder(descriptor: rpd) else { return }
        enc.setRenderPipelineState(pipe)
        enc.setFragmentBytes(&uniforms, length: MemoryLayout<LensShaderUniforms>.stride, index: 0)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
        cmd.present(drawable)
        cmd.commit()

        if !isInteractiveDrag && releaseLiftAt == nil && posSpring.settled && liftSpring.settled {
            view.isPaused = true
        }
    }
}

#if os(iOS)
private struct MetalLensOverlayView: UIViewRepresentable {
    let selectedIndex: Int
    let itemCount: Int
    let isDark: Bool
    let size: CGSize
    let dragFraction: Double?

    func makeCoordinator() -> CleanRoomLensRenderer { CleanRoomLensRenderer() }

    func makeUIView(context: Context) -> MTKView {
        let view = MTKView(frame: .zero, device: context.coordinator.device)
        view.colorPixelFormat = .bgra8Unorm
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        view.isOpaque = false
        view.backgroundColor = .clear
        view.isUserInteractionEnabled = false
        view.delegate = context.coordinator
        context.coordinator.attach(view)
        return view
    }

    func updateUIView(_ uiView: MTKView, context: Context) {
        context.coordinator.update(selectedIndex: selectedIndex, itemCount: itemCount, isDark: isDark, size: size)
        if let f = dragFraction {
            context.coordinator.handleDrag(fraction: f, active: true)
        } else if context.coordinator.isInteractiveDrag {
            context.coordinator.handleDrag(fraction: Double(selectedIndex) / Double(max(1, itemCount - 1)), active: false)
        }
    }
}
#else
private struct MetalLensOverlayView: NSViewRepresentable {
    let selectedIndex: Int
    let itemCount: Int
    let isDark: Bool
    let size: CGSize
    let dragFraction: Double?

    func makeCoordinator() -> CleanRoomLensRenderer { CleanRoomLensRenderer() }

    func makeNSView(context: Context) -> MTKView {
        let view = MTKView(frame: .zero, device: context.coordinator.device)
        view.colorPixelFormat = .bgra8Unorm
        view.clearColor = MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
        view.wantsLayer = true
        view.layer?.isOpaque = false
        view.delegate = context.coordinator
        context.coordinator.attach(view)
        return view
    }

    func updateNSView(_ nsView: MTKView, context: Context) {
        context.coordinator.update(selectedIndex: selectedIndex, itemCount: itemCount, isDark: isDark, size: size)
        if let f = dragFraction {
            context.coordinator.handleDrag(fraction: f, active: true)
        } else if context.coordinator.isInteractiveDrag {
            context.coordinator.handleDrag(fraction: Double(selectedIndex) / Double(max(1, itemCount - 1)), active: false)
        }
    }
}
#endif

/// 1:1 极清液态玻璃悬浮底栏（Metal 折射透镜 + 分离式圆形搜索球）。
struct LiquidGlassFloatingTabBar: View {
    @Binding var selectedTab: Int
    let compact: Bool
    let accentColor: Color
    @Environment(\.colorScheme) private var colorScheme
    @State private var dragFraction: Double?

    private let mainTabs: [LiquidGlassTabDescriptor] = [
        .init(id: 0, title: "推荐", icon: .home),
        .init(id: 2, title: "封面流", icon: .coverFlow),
        .init(id: 3, title: "音乐库", icon: .library),
        .init(id: 4, title: "平台", icon: .platforms),
    ]

    private var activeIndex: Int {
        mainTabs.firstIndex(where: { $0.id == selectedTab }) ?? 0
    }

    var body: some View {
        let barH: CGFloat = compact ? 52 : 58
        let spec = CodaLiquidGlassSpec.resolved(for: colorScheme)
        let inactiveInk = spec.secondaryInk

        HStack(spacing: compact ? 8 : 10) {
            GeometryReader { geo in
                ZStack {
                    if mainTabs.contains(where: { $0.id == selectedTab }) {
                        MetalLensOverlayView(
                            selectedIndex: activeIndex,
                            itemCount: mainTabs.count,
                            isDark: spec.isDark,
                            size: geo.size,
                            dragFraction: dragFraction
                        )
                    }

                    HStack(spacing: 0) {
                        ForEach(mainTabs) { item in
                            let active = selectedTab == item.id
                            Button(action: { selectedTab = item.id }) {
                                VStack(spacing: 2) {
                                    CodaIconView(
                                        kind: item.icon,
                                        color: active ? accentColor : inactiveInk,
                                        size: compact ? 16 : 18,
                                        isActive: active
                                    )
                                    Text(item.title)
                                        .font(.system(size: compact ? 9.5 : 10, weight: active ? .semibold : .medium))
                                }
                                .foregroundColor(active ? accentColor : inactiveInk)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.horizontal, 5)
                }
                .contentShape(Capsule())
                .simultaneousGesture(
                    DragGesture(minimumDistance: 8)
                        .onChanged { value in
                            let frac = min(max(Double(value.location.x / max(geo.size.width, 1)), 0.0), 1.0)
                            dragFraction = frac
                        }
                        .onEnded { value in
                            let frac = min(max(Double(value.location.x / max(geo.size.width, 1)), 0.0), 1.0)
                            let idx = min(mainTabs.count - 1, max(0, Int((frac * Double(mainTabs.count - 1)).rounded())))
                            selectedTab = mainTabs[idx].id
                            dragFraction = nil
                        }
                )
            }
            .frame(height: barH)
            .codaLiquidGlass(in: Capsule(), interactive: true)

            Button(action: { selectedTab = 1 }) {
                CodaIconView(
                    kind: .search,
                    color: selectedTab == 1 ? accentColor : spec.primaryInk.opacity(0.86),
                    size: compact ? 18 : 20,
                    isActive: selectedTab == 1
                )
                .frame(width: barH, height: barH)
                .codaLiquidGlass(in: Circle(), interactive: true)
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
    }
}
