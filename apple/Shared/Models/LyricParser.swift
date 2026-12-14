// Apple 全端共享 LRC 歌词解析、片头制作人员行过滤与二分时间轴定位器。

import Foundation

public enum LyricParser {
    private static let metadataPrefixes = [
        "作词", "作曲", "编曲", "制作人", "混音", "母带", "出品", "版权", "Lyrics", "Composed",
    ]

    public static func parseLrc(_ rawLrc: String, translationLrc: String? = nil, filterMetadata: Bool = true) -> [LyricLineModel] {
        var lines = parseRaw(rawLrc)
        if let transRaw = translationLrc, !transRaw.isEmpty {
            let trans = parseRaw(transRaw)
            lines = lines.map { line in
                let matched = trans
                    .filter { abs($0.startMs - line.startMs) <= 350 }
                    .min { abs($0.startMs - line.startMs) < abs($1.startMs - line.startMs) }
                if let text = matched?.text, !text.isEmpty, text != "//" {
                    return LyricLineModel(id: line.id, startMs: line.startMs, endMs: line.endMs, text: line.text, translation: text)
                }
                return line
            }
        }

        if filterMetadata && lines.count > 3 {
            var startIndex = 0
            while startIndex < min(lines.count - 1, 8), isMetadataCredit(lines[startIndex].text) {
                startIndex += 1
            }
            lines = Array(lines.dropFirst(startIndex))
        }
        return lines
    }

    private static func isMetadataCredit(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        return metadataPrefixes.contains { prefix in
            trimmed.hasPrefix("\(prefix):") || trimmed.hasPrefix("\(prefix)：")
        }
    }

    private static func parseRaw(_ raw: String) -> [LyricLineModel] {
        guard !raw.isEmpty,
              let regex = try? NSRegularExpression(pattern: "\\[(\\d{1,3}):(\\d{1,2})(?:[.:](\\d{1,3}))?\\]") else {
            return []
        }

        var result: [LyricLineModel] = []
        for rawLine in raw.components(separatedBy: .newlines) {
            let nsLine = rawLine as NSString
            let range = NSRange(location: 0, length: nsLine.length)
            let matches = regex.matches(in: rawLine, range: range)
            if matches.isEmpty { continue }

            let cleanText = regex.stringByReplacingMatches(in: rawLine, range: range, withTemplate: "")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            if cleanText.isEmpty { continue }

            for m in matches {
                let min = Int(nsLine.substring(with: m.range(at: 1))) ?? 0
                let sec = Int(nsLine.substring(with: m.range(at: 2))) ?? 0
                let fracStr = m.range(at: 3).location != NSNotFound ? nsLine.substring(with: m.range(at: 3)) : "0"
                let fracMs: Int
                switch fracStr.count {
                case 1: fracMs = (Int(fracStr) ?? 0) * 100
                case 2: fracMs = (Int(fracStr) ?? 0) * 10
                default: fracMs = Int(fracStr.prefix(3)) ?? 0
                }
                let startMs = min * 60_000 + sec * 1000 + fracMs
                result.append(
                    LyricLineModel(
                        id: "l-\(startMs)-\(result.count)",
                        startMs: startMs,
                        endMs: startMs + 4000,
                        text: cleanText,
                        translation: nil
                    )
                )
            }
        }

        result.sort { $0.startMs < $1.startMs }
        return result.enumerated().map { idx, item in
            let nextEnd = idx + 1 < result.count ? max(item.startMs + 200, result[idx + 1].startMs) : item.startMs + 5000
            return LyricLineModel(id: item.id, startMs: item.startMs, endMs: nextEnd, text: item.text, translation: item.translation)
        }
    }

    public static func findActiveIndex(lines: [LyricLineModel], positionMs: Int, offsetMs: Int = 0) -> Int {
        guard !lines.isEmpty else { return -1 }
        let target = positionMs + offsetMs
        if target < lines[0].startMs { return -1 }
        var lo = 0
        var hi = lines.count - 1
        var ans = 0
        while lo <= hi {
            let mid = (lo + hi) >> 1
            if lines[mid].startMs <= target {
                ans = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        return ans
    }
}
