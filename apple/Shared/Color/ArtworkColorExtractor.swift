// Apple 全端封面色彩量化提取器、自适应高对比度配色（与 Windows BT.709 0.62 阈值 1:1 对齐）及带防盗链头的封面加载器。

import Foundation
import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

public struct AdaptiveContrastPalette: Equatable, Sendable {
    public let isLightBackground: Bool
    public let primaryInk: Color
    public let secondaryInk: Color
    public let subtleInk: Color
    public let pillFill: Color
    public let pillBorder: Color
    public let trackFill: Color
    public let trackActiveFill: Color

    /// 与 Windows AdaptiveContrast.cs 一致的 ITU-R BT.709 相对亮度阈值（0.62）。
    public static func resolve(luminance: Double) -> AdaptiveContrastPalette {
        if luminance >= 0.62 {
            return AdaptiveContrastPalette(
                isLightBackground: true,
                primaryInk: Color(red: 0.08, green: 0.08, blue: 0.11),
                secondaryInk: Color(red: 0.16, green: 0.16, blue: 0.21).opacity(0.76),
                subtleInk: Color(red: 0.16, green: 0.16, blue: 0.21).opacity(0.56),
                pillFill: Color.black.opacity(0.10),
                pillBorder: Color.black.opacity(0.18),
                trackFill: Color.black.opacity(0.18),
                trackActiveFill: Color(red: 0.10, green: 0.10, blue: 0.14)
            )
        }
        return AdaptiveContrastPalette(
            isLightBackground: false,
            primaryInk: .white,
            secondaryInk: Color.white.opacity(0.72),
            subtleInk: Color.white.opacity(0.56),
            pillFill: Color.white.opacity(0.12),
            pillBorder: Color.white.opacity(0.24),
            trackFill: Color.white.opacity(0.24),
            trackActiveFill: .white
        )
    }
}

public enum MediaArtworkFetcher {
    private static let cache: NSCache<NSString, NSData> = {
        let c = NSCache<NSString, NSData>()
        c.countLimit = 120
        c.totalCostLimit = 36 * 1024 * 1024
        return c
    }()

    public static func requiresCustomHeaders(for urlString: String) -> Bool {
        false
    }

    public static func fetchData(from urlString: String, referer: String? = nil) async -> Data? {
        let key = urlString as NSString
        if let hit = cache.object(forKey: key) {
            return Data(referencing: hit)
        }
        guard let url = URL(string: urlString) else { return nil }
        if url.isFileURL {
            guard let data = try? Data(contentsOf: url), !data.isEmpty else { return nil }
            cache.setObject(data as NSData, forKey: key, cost: data.count)
            return data
        }
        var req = URLRequest(url: url, timeoutInterval: 10)
        req.setValue(DirectHttp.chromeUA, forHTTPHeaderField: "User-Agent")
        if let ref = referer, !ref.isEmpty {
            req.setValue(ref, forHTTPHeaderField: "Referer")
        }
        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                return nil
            }
            guard !data.isEmpty else { return nil }
            cache.setObject(data as NSData, forKey: key, cost: data.count)
            return data
        } catch {
            return nil
        }
    }
}

public struct ArtworkFluidPalette: Equatable {
    public let primary: Color
    public let secondary: Color
    public let accent: Color
    public let deep: Color
    public let luminance: Double

    public init(primary: Color, secondary: Color, accent: Color, deep: Color, luminance: Double = 0.16) {
        self.primary = primary
        self.secondary = secondary
        self.accent = accent
        self.deep = deep
        self.luminance = luminance
    }

    public static let fallback = ArtworkFluidPalette(
        primary: Color(red: 0.24, green: 0.14, blue: 0.34),
        secondary: Color(red: 0.11, green: 0.15, blue: 0.28),
        accent: Color(red: 0.988, green: 0.235, blue: 0.267),
        deep: Color(red: 0.05, green: 0.05, blue: 0.08),
        luminance: 0.16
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
            deep: Color(red: 0.047, green: 0.051, blue: 0.075),
            luminance: 0.18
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
        var totalLum = 0.0
        var totalPixels = 0.0
        for idx in stride(from: 0, to: buffer.count, by: 4) {
            let r = Double(buffer[idx]) / 255.0
            let g = Double(buffer[idx + 1]) / 255.0
            let b = Double(buffer[idx + 2]) / 255.0
            let a = Double(buffer[idx + 3]) / 255.0
            if a < 0.25 { continue }

            totalLum += 0.2126 * r + 0.7152 * g + 0.0722 * b
            totalPixels += 1.0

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

        let avgLum = totalPixels > 0 ? (totalLum / totalPixels) : 0.18
        let sorted = buckets.values.sorted { $0.weight > $1.weight }
        guard let top1 = sorted.first else {
            return ArtworkFluidPalette(
                primary: Color(red: 0.24, green: 0.14, blue: 0.34),
                secondary: Color(red: 0.11, green: 0.15, blue: 0.28),
                accent: Color(red: 0.988, green: 0.235, blue: 0.267),
                deep: Color(red: 0.047, green: 0.051, blue: 0.075),
                luminance: avgLum
            )
        }
        let c1 = normalizedColor(top1, brightnessScale: 0.65)
        let c2 = sorted.count > 1 ? normalizedColor(sorted[1], brightnessScale: 0.45) : normalizedColor(top1, brightnessScale: 0.36)
        let acc = normalizedColor(top1, brightnessScale: 1.05)

        return ArtworkFluidPalette(
            primary: c1,
            secondary: c2,
            accent: acc,
            deep: Color(red: 0.047, green: 0.051, blue: 0.075),
            luminance: avgLum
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
