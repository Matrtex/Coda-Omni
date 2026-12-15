// Apple 端纯净离线演示种子与高饱和封面生成器：仅在显式启动展示参数时激活，绝不包含任何商业音乐平台或第三方版权数据。

import CoreGraphics
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

public enum ShowcaseLaunchOptions {
    public static var isDemoShowcase: Bool {
        let args = ProcessInfo.processInfo.arguments
        return args.contains("-DEMO_SHOWCASE") || UserDefaults.standard.bool(forKey: "DEMO_SHOWCASE")
    }

    public static var forcedColorScheme: ColorScheme? {
        if let val = argValue(for: "-COLOR_SCHEME")?.lowercased() ?? UserDefaults.standard.string(forKey: "COLOR_SCHEME")?.lowercased() {
            if val == "light" { return .light }
            if val == "dark" { return .dark }
        }
        return nil
    }

    public static var initialTab: Int {
        if let raw = argValue(for: "-DEMO_TAB") ?? UserDefaults.standard.string(forKey: "DEMO_TAB"),
           let num = Int(raw) {
            return num
        }
        return 0
    }

    public static var openNowPlayingOnLaunch: Bool {
        let args = ProcessInfo.processInfo.arguments
        return args.contains("-DEMO_NOW_PLAYING") || UserDefaults.standard.bool(forKey: "DEMO_NOW_PLAYING")
    }

    private static func argValue(for flag: String) -> String? {
        let args = ProcessInfo.processInfo.arguments
        guard let idx = args.firstIndex(of: flag), idx + 1 < args.count else { return nil }
        return args[idx + 1]
    }
}

public enum ShowcaseSeed {
    public static func demoSongs() -> [SongModel] {
        let specs: [(String, String, String, String, Int, CGColor, CGColor, CGColor)] = [
            (
                "demo-aurora",
                "极光漫步 (Aurora Walk)",
                "Linnea · 合成器氛围作品",
                "Nocturne in Glass",
                224_000,
                CGColor(red: 0.98, green: 0.24, blue: 0.42, alpha: 1),
                CGColor(red: 0.44, green: 0.18, blue: 0.85, alpha: 1),
                CGColor(red: 0.10, green: 0.12, blue: 0.28, alpha: 1)
            ),
            (
                "demo-glass",
                "玻璃海湾 (Glass Cove)",
                "Coda Synth Lab",
                "Liquid Refraction",
                198_000,
                CGColor(red: 0.12, green: 0.72, blue: 0.86, alpha: 1),
                CGColor(red: 0.16, green: 0.34, blue: 0.78, alpha: 1),
                CGColor(red: 0.06, green: 0.14, blue: 0.24, alpha: 1)
            ),
            (
                "demo-neon",
                "午夜霓虹序曲",
                "Aria Chen",
                "Velvet City 2026",
                245_000,
                CGColor(red: 0.96, green: 0.46, blue: 0.18, alpha: 1),
                CGColor(red: 0.78, green: 0.15, blue: 0.48, alpha: 1),
                CGColor(red: 0.16, green: 0.07, blue: 0.18, alpha: 1)
            ),
            (
                "demo-jade",
                "翡翠林风 (Forest Echo)",
                "Kaito Takahashi",
                "Still Horizon",
                210_000,
                CGColor(red: 0.10, green: 0.78, blue: 0.56, alpha: 1),
                CGColor(red: 0.06, green: 0.44, blue: 0.52, alpha: 1),
                CGColor(red: 0.04, green: 0.14, blue: 0.16, alpha: 1)
            ),
            (
                "demo-starlight",
                "星辰潮汐 (Starlight Tide)",
                "Linnea",
                "Clear Frequencies",
                236_000,
                CGColor(red: 0.38, green: 0.46, blue: 0.98, alpha: 1),
                CGColor(red: 0.76, green: 0.32, blue: 0.92, alpha: 1),
                CGColor(red: 0.08, green: 0.09, blue: 0.22, alpha: 1)
            ),
        ]

        return specs.map { id, title, artist, album, dur, c1, c2, c3 in
            let url = renderCoverPng(id: id, top: c1, mid: c2, deep: c3)
            return SongModel(
                id: id,
                sourceId: "local-showcase",
                title: title,
                artistText: artist,
                albumName: album,
                durationMs: dur,
                coverUrl: url?.absoluteString,
                quality: "jymaster"
            )
        }
    }

    public static func demoYrcLyrics() -> [LyricLineModel] {
        let yrc = """
        [8000,4800](8000,800,0)夜(8800,800,0)色(9600,900,0)轻(10500,900,0)轻(11400,1400,0)落(12000,800,0)下
        [14000,5200](14000,900,0)玻(14900,900,0)璃(15800,900,0)折(16700,900,0)射(17600,1600,0)微(18400,800,0)光
        [20000,6200](20000,900,0)让(20900,850,0)每(21750,850,0)一(22600,900,0)段(23500,1000,0)旋(24500,1700,0)律
        [27000,5600](27000,1000,0)跨(28000,900,0)越(28900,900,0)所(29800,900,0)有(30700,1900,0)边(31600,1000,0)界
        """
        let trans = """
        [00:08.00]Night falls softly over the horizon
        [00:14.00]Liquid glass refracts the subtle glow
        [00:20.00]Let every flowing melody drift freely
        [00:27.00]Crossing every boundary with zero walls
        """
        return LyricParser.parseLrc(yrc, translationLrc: trans, filterMetadata: false)
    }

    public static func demoComments() -> [CommentItemModel] {
        [
            CommentItemModel(id: "c1", nickname: "流光听友", content: "封面的珊瑚紫流光跟随歌词渐亮节奏太治愈了。", likedCount: 128),
            CommentItemModel(id: "c2", nickname: "AudioCraft", content: "纯原生架构配合逐字卡拉OK同步，帧率非常丝滑。", likedCount: 86),
            CommentItemModel(id: "c3", nickname: "MiniHost", content: "从桌面到手表全平台一致的纯净体验！", likedCount: 54),
        ]
    }

    public static func demoPlugins() -> [PluginSummaryModel] {
        [
            PluginSummaryModel(id: "local.sandbox.demo", name: "本地离线合成示例包", version: "1.0.0", mode: "enabled", active: true),
            PluginSummaryModel(id: "lx.compat.sample", name: "洛雪 script-compat 运行时验证", version: "1.2.0", mode: "enabled", active: true),
        ]
    }

    private static func renderCoverPng(id: String, top: CGColor, mid: CGColor, deep: CGColor) -> URL? {
        let outUrl = FileManager.default.temporaryDirectory.appendingPathComponent("coda-cover-\(id).png")
        if FileManager.default.fileExists(atPath: outUrl.path) {
            return outUrl
        }
        let size = 360
        let space = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: nil,
            width: size,
            height: size,
            bitsPerComponent: 8,
            bytesPerRow: size * 4,
            space: space,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }

        let colors = [top, mid, deep] as CFArray
        let locations: [CGFloat] = [0.0, 0.52, 1.0]
        if let grad = CGGradient(colorsSpace: space, colors: colors, locations: locations) {
            ctx.drawLinearGradient(
                grad,
                start: CGPoint(x: 0, y: size),
                end: CGPoint(x: size, y: 0),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        }

        // 叠绘柔和唱片圆环以提升专辑封面质感
        ctx.setStrokeColor(CGColor(red: 1, green: 1, blue: 1, alpha: 0.28))
        ctx.setLineWidth(3)
        ctx.strokeEllipse(in: CGRect(x: 68, y: 68, width: 224, height: 224))
        ctx.setStrokeColor(CGColor(red: 1, green: 1, blue: 1, alpha: 0.14))
        ctx.setLineWidth(1.5)
        ctx.strokeEllipse(in: CGRect(x: 112, y: 112, width: 136, height: 136))

        guard let cgImage = ctx.makeImage(),
              let dest = CGImageDestinationCreateWithURL(outUrl as CFURL, UTType.png.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(dest, cgImage, nil)
        return CGImageDestinationFinalize(dest) ? outUrl : nil
    }
}

public struct ArtworkThumbnailView: View {
    public let urlString: String?
    public let cornerRadius: CGFloat

    public init(urlString: String?, cornerRadius: CGFloat = 14) {
        self.urlString = urlString
        self.cornerRadius = cornerRadius
    }

    public var body: some View {
        Group {
            if let str = urlString, let url = URL(string: str) {
                if url.isFileURL, let cgImg = loadLocalCGImage(url: url) {
                    Image(decorative: cgImg, scale: 1.0)
                        .resizable()
                        .scaledToFill()
                } else {
                    AsyncImage(url: url) { phase in
                        if case .success(let img) = phase {
                            img.resizable().scaledToFill()
                        } else {
                            fallbackView
                        }
                    }
                }
            } else {
                fallbackView
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
    }

    private func loadLocalCGImage(url: URL) -> CGImage? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(src, 0, nil)
    }

    private var fallbackView: some View {
        LinearGradient(
            colors: [Color(red: 0.98, green: 0.24, blue: 0.42), Color(red: 0.42, green: 0.22, blue: 0.85)],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
        .overlay(
            Image(systemName: "music.note")
                .font(.title3.weight(.semibold))
                .foregroundColor(.white.opacity(0.9))
        )
    }
}
