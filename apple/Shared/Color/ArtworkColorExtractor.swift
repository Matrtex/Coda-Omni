// Apple 全端封面色彩量化提取器：基于 CGImage 降采样提取主色与四色流光色板（支持 iPod touch 低内存降级）。

import Foundation
import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

public struct ArtworkFluidPalette: Equatable {
    public let primary: Color
    public let secondary: Color
    public let accent: Color
    public let deep: Color

    public init(primary: Color, secondary: Color, accent: Color, deep: Color) {
        self.primary = primary
        self.secondary = secondary
        self.accent = accent
        self.deep = deep
    }

    public static let fallback = ArtworkFluidPalette(
        primary: Color(red: 0.24, green: 0.14, blue: 0.34),
        secondary: Color(red: 0.11, green: 0.15, blue: 0.28),
        accent: Color(red: 0.988, green: 0.235, blue: 0.267),
        deep: Color(red: 0.05, green: 0.05, blue: 0.08)
    )

    public static func seeded(for text: String) -> ArtworkFluidPalette {
        var hash: UInt64 = 14695981039346656037
        for byte in text.utf8 {
            hash ^= UInt64(byte)
            hash &*= 1099511628211
        }
        let hueA = Double(hash % 360) / 360.0
        let hueB = Double((hash >> 8) % 360) / 360.0
        return ArtworkFluidPalette(
            primary: Color(hue: hueA, saturation: 0.52, brightness: 0.36),
            secondary: Color(hue: hueB, saturation: 0.48, brightness: 0.24),
            accent: Color(hue: hueA, saturation: 0.72, brightness: 0.85),
            deep: Color(red: 0.047, green: 0.051, blue: 0.075)
        )
    }

    public static func extract(fromImageData data: Data) -> ArtworkFluidPalette? {
        guard let cgImage = decodeCGImage(from: data) else { return nil }
        let sampleSize = 18
        let bytesPerPixel = 4
        let bytesPerRow = sampleSize * bytesPerPixel
        var buffer = [UInt8](repeating: 0, count: sampleSize * sampleSize * bytesPerPixel)

        guard let ctx = CGContext(
            data: &buffer,
            width: sampleSize,
            height: sampleSize,
            bitsPerComponent: 8,
            bytesPerRow: bytesPerRow,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }

        ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: sampleSize, height: sampleSize))

        var buckets: [Int: (r: Double, g: Double, b: Double, weight: Double)] = [:]
        for idx in stride(from: 0, to: buffer.count, by: 4) {
            let r = Double(buffer[idx]) / 255.0
            let g = Double(buffer[idx + 1]) / 255.0
            let b = Double(buffer[idx + 2]) / 255.0
            let a = Double(buffer[idx + 3]) / 255.0
            if a < 0.25 { continue }

            let maxC = max(r, max(g, b))
            let minC = min(r, min(g, b))
            let lum = (maxC + minC) / 2.0
            if lum < 0.08 || lum > 0.94 { continue }

            let sat = maxC - minC
            let qr = Int(r * 5)
            let qg = Int(g * 5)
            let qb = Int(b * 5)
            let key = (qr << 8) | (qg << 4) | qb
            let w = 1.0 + sat * 2.5

            let prev = buckets[key] ?? (0, 0, 0, 0)
            buckets[key] = (prev.r + r * w, prev.g + g * w, prev.b + b * w, prev.weight + w)
        }

        let sorted = buckets.values.sorted { $0.weight > $1.weight }
        guard let top1 = sorted.first else { return nil }
        let c1 = normalizedColor(top1, brightnessScale: 0.65)
        let c2 = sorted.count > 1 ? normalizedColor(sorted[1], brightnessScale: 0.45) : normalizedColor(top1, brightnessScale: 0.36)
        let acc = normalizedColor(top1, brightnessScale: 1.05)

        return ArtworkFluidPalette(
            primary: c1,
            secondary: c2,
            accent: acc,
            deep: Color(red: 0.047, green: 0.051, blue: 0.075)
        )
    }

    private static func normalizedColor(_ bucket: (r: Double, g: Double, b: Double, weight: Double), brightnessScale: Double) -> Color {
        let w = max(bucket.weight, 0.001)
        let r = min(1.0, (bucket.r / w) * brightnessScale)
        let g = min(1.0, (bucket.g / w) * brightnessScale)
        let b = min(1.0, (bucket.b / w) * brightnessScale)
        return Color(red: r, green: g, blue: b)
    }

    private static func decodeCGImage(from data: Data) -> CGImage? {
        #if canImport(UIKit)
        return UIImage(data: data)?.cgImage
        #elseif canImport(AppKit)
        guard let image = NSImage(data: data) else { return nil }
        var rect = CGRect(origin: .zero, size: image.size)
        return image.cgImage(forProposedRect: &rect, context: nil, hints: nil)
        #else
        return nil
        #endif
    }
}
