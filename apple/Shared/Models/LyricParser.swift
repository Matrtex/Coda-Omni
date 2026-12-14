// Apple 全端共享多格式歌词解析器：支持 LRC、YRC 逐字、AMLL TTML 逐字、双语翻译、罗马音与逐字高亮游标。

import Foundation

public struct LyricWordModel: Equatable {
    public let text: String
    public let startMs: Int
    public let endMs: Int

    public init(text: String, startMs: Int, endMs: Int) {
        self.text = text
        self.startMs = startMs
        self.endMs = max(startMs + 1, endMs)
    }
}

public struct LyricLineModel: Identifiable, Equatable {
    public let id: String
    public let startMs: Int
    public let endMs: Int
    public let text: String
    public let words: [LyricWordModel]
    public let translation: String?
    public let romanization: String?
    public let isSecondaryAgent: Bool

    public init(
        id: String,
        startMs: Int,
        endMs: Int,
        text: String,
        words: [LyricWordModel] = [],
        translation: String? = nil,
        romanization: String? = nil,
        isSecondaryAgent: Bool = false
    ) {
        self.id = id
        self.startMs = startMs
        self.endMs = endMs
        self.text = text
        self.words = words
        self.translation = translation
        self.romanization = romanization
        self.isSecondaryAgent = isSecondaryAgent
    }
}

public struct LyricCursorModel: Equatable {
    public let lineIndex: Int
    public let wordIndex: Int
    public let wordProgress: Double
}

public enum LyricParser {
    private static let metadataPrefixes = [
        "作词", "作曲", "编曲", "词", "曲", "制作人", "混音", "母带", "出品", "版权", "Lyrics", "Composed", "Arranged",
    ]

    public static func parseLrc(
        _ rawLrc: String,
        translationLrc: String? = nil,
        romanizationLrc: String? = nil,
        filterMetadata: Bool = true
    ) -> [LyricLineModel] {
        var lines = parseAutoDetect(rawLrc)

        if let transRaw = translationLrc, !transRaw.isEmpty {
            let trans = parseRawLrc(transRaw)
            lines = mergeAux(lines: lines, aux: trans, isTranslation: true)
        }
        if let romanRaw = romanizationLrc, !romanRaw.isEmpty {
            let roman = parseRawLrc(romanRaw)
            lines = mergeAux(lines: lines, aux: roman, isTranslation: false)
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

    public static func parseAutoDetect(_ raw: String) -> [LyricLineModel] {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return [] }
        if trimmed.contains("<tt") || trimmed.contains("<p ") {
            let ttmlLines = parseTtml(trimmed)
            if !ttmlLines.isEmpty { return ttmlLines }
        }
        if trimmed.contains("](") && trimmed.contains(",") {
            let yrcLines = parseYrc(trimmed)
            if !yrcLines.isEmpty { return yrcLines }
        }
        return parseRawLrc(trimmed)
    }

    public static func parseYrc(_ yrcText: String) -> [LyricLineModel] {
        guard let lineRegex = try? NSRegularExpression(pattern: "^\\[(\\d+),(\\d+)\\](.*)$"),
              let wordRegex = try? NSRegularExpression(pattern: "\\((\\d+),(\\d+),\\d+\\)([^(]*)") else {
            return []
        }

        var lines: [LyricLineModel] = []
        for rawLine in yrcText.components(separatedBy: .newlines) {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty || trimmed.hasPrefix("{") { continue }
            let nsLine = trimmed as NSString
            guard let lm = lineRegex.firstMatch(in: trimmed, range: NSRange(location: 0, length: nsLine.length)) else {
                continue
            }
            let startMs = Int(nsLine.substring(with: lm.range(at: 1))) ?? 0
            let durationMs = Int(nsLine.substring(with: lm.range(at: 2))) ?? 4000
            let body = nsLine.substring(with: lm.range(at: 3)) as NSString

            var words: [LyricWordModel] = []
            for wm in wordRegex.matches(in: body as String, range: NSRange(location: 0, length: body.length)) {
                let wStart = Int(body.substring(with: wm.range(at: 1))) ?? startMs
                let wDur = Int(body.substring(with: wm.range(at: 2))) ?? 200
                let wText = body.substring(with: wm.range(at: 3))
                if !wText.isEmpty {
                    words.append(LyricWordModel(text: wText, startMs: wStart, endMs: wStart + max(wDur, 1)))
                }
            }
            let fullText = words.map { $0.text }.joined().trimmingCharacters(in: .whitespacesAndNewlines)
            if fullText.isEmpty { continue }

            lines.append(
                LyricLineModel(
                    id: "yrc-\(startMs)-\(lines.count)",
                    startMs: startMs,
                    endMs: startMs + max(durationMs, 1),
                    text: fullText,
                    words: words
                )
            )
        }
        return lines.sorted { $0.startMs < $1.startMs }
    }

    public static func parseTtml(_ xmlText: String) -> [LyricLineModel] {
        guard let pRegex = try? NSRegularExpression(pattern: "<p\\b([^>]*)>([\\s\\S]*?)</p>", options: .caseInsensitive),
              let spanRegex = try? NSRegularExpression(pattern: "<span\\b([^>]*)>([\\s\\S]*?)</span>", options: .caseInsensitive) else {
            return []
        }

        let nsXml = xmlText as NSString
        var lines: [LyricLineModel] = []
        for pm in pRegex.matches(in: xmlText, range: NSRange(location: 0, length: nsXml.length)) {
            let pAttrs = nsXml.substring(with: pm.range(at: 1))
            let pInner = nsXml.substring(with: pm.range(at: 2))
            guard let beginRaw = extractXmlAttr(pAttrs, name: "begin") else { continue }
            let startMs = parseTimestampToMs(beginRaw)
            let endMs = extractXmlAttr(pAttrs, name: "end").map(parseTimestampToMs) ?? (startMs + 4000)
            let isSecondary = (extractXmlAttr(pAttrs, name: "ttm:agent") ?? "").contains("v2")

            var words: [LyricWordModel] = []
            var translation: String?
            var romanization: String?

            let nsInner = pInner as NSString
            for sm in spanRegex.matches(in: pInner, range: NSRange(location: 0, length: nsInner.length)) {
                let sAttrs = nsInner.substring(with: sm.range(at: 1))
                let rawContent = stripHtmlTags(nsInner.substring(with: sm.range(at: 2)))
                let role = extractXmlAttr(sAttrs, name: "ttm:role")

                if role == "x-translation" {
                    let clean = rawContent.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !clean.isEmpty { translation = (translation.map { "\($0) " } ?? "") + clean }
                    continue
                }
                if role == "x-roman" {
                    let clean = rawContent.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !clean.isEmpty { romanization = (romanization.map { "\($0) " } ?? "") + clean }
                    continue
                }
                if role == "x-bg" { continue }

                if let wb = extractXmlAttr(sAttrs, name: "begin"), !rawContent.isEmpty {
                    let ws = parseTimestampToMs(wb)
                    let we = extractXmlAttr(sAttrs, name: "end").map(parseTimestampToMs) ?? (ws + 200)
                    words.append(LyricWordModel(text: rawContent, startMs: ws, endMs: max(we, ws + 1)))
                }
            }

            let plain = !words.isEmpty
                ? words.map { $0.text }.joined().trimmingCharacters(in: .whitespacesAndNewlines)
                : stripHtmlTags(pInner).trimmingCharacters(in: .whitespacesAndNewlines)
            if plain.isEmpty { continue }

            lines.append(
                LyricLineModel(
                    id: "ttml-\(startMs)-\(lines.count)",
                    startMs: startMs,
                    endMs: max(endMs, startMs + 100),
                    text: plain,
                    words: words,
                    translation: translation,
                    romanization: romanization,
                    isSecondaryAgent: isSecondary
                )
            )
        }
        return lines.sorted { $0.startMs < $1.startMs }
    }

    public static func parseTimestampToMs(_ raw: String) -> Int {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.hasSuffix("ms") { return Int(Double(s.dropLast(2)) ?? 0) }
        if s.hasSuffix("s") { return Int(((Double(s.dropLast(1)) ?? 0) * 1000.0).rounded()) }
        let parts = s.split(separator: ":")
        if parts.count == 3 {
            let h = Double(parts[0]) ?? 0
            let m = Double(parts[1]) ?? 0
            let sec = Double(parts[2]) ?? 0
            return Int(((h * 3600.0 + m * 60.0 + sec) * 1000.0).rounded())
        }
        if parts.count == 2 {
            let m = Double(parts[0]) ?? 0
            let sec = Double(parts[1]) ?? 0
            return Int(((m * 60.0 + sec) * 1000.0).rounded())
        }
        return Int(((Double(s) ?? 0) * 1000.0).rounded())
    }

    private static func extractXmlAttr(_ attrs: String, name: String) -> String? {
        guard let re = try? NSRegularExpression(pattern: "(?:^|\\s)\(NSRegularExpression.escapedPattern(for: name))\\s*=\\s*\"([^\"]*)\"", options: .caseInsensitive) else {
            return nil
        }
        let ns = attrs as NSString
        guard let m = re.firstMatch(in: attrs, range: NSRange(location: 0, length: ns.length)) else { return nil }
        return ns.substring(with: m.range(at: 1))
    }

    private static func stripHtmlTags(_ raw: String) -> String {
        raw.replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression)
            .replacingOccurrences(of: "&amp;", with: "&")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&apos;", with: "'")
    }

    private static func mergeAux(lines: [LyricLineModel], aux: [LyricLineModel], isTranslation: Bool) -> [LyricLineModel] {
        lines.map { line in
            let matched = aux
                .filter { abs($0.startMs - line.startMs) <= 350 }
                .min { abs($0.startMs - line.startMs) < abs($1.startMs - line.startMs) }
            guard let text = matched?.text, !text.isEmpty, text != "//" else { return line }
            return LyricLineModel(
                id: line.id,
                startMs: line.startMs,
                endMs: line.endMs,
                text: line.text,
                words: line.words,
                translation: isTranslation ? text : line.translation,
                romanization: isTranslation ? line.romanization : text,
                isSecondaryAgent: line.isSecondaryAgent
            )
        }
    }

    private static func isMetadataCredit(_ text: String) -> Bool {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        return metadataPrefixes.contains { prefix in
            trimmed.hasPrefix("\(prefix):") || trimmed.hasPrefix("\(prefix)：")
        }
    }

    private static func parseRawLrc(_ raw: String) -> [LyricLineModel] {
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
                result.append(LyricLineModel(id: "l-\(startMs)-\(result.count)", startMs: startMs, endMs: startMs + 4000, text: cleanText))
            }
        }

        result.sort { $0.startMs < $1.startMs }
        return result.enumerated().map { idx, item in
            let nextEnd = idx + 1 < result.count ? max(item.startMs + 200, result[idx + 1].startMs) : item.startMs + 5000
            return LyricLineModel(id: item.id, startMs: item.startMs, endMs: nextEnd, text: item.text)
        }
    }

    public static func findActiveIndex(lines: [LyricLineModel], positionMs: Int, offsetMs: Int = 0) -> Int {
        findCursor(lines: lines, positionMs: positionMs, offsetMs: offsetMs).lineIndex
    }

    public static func findCursor(lines: [LyricLineModel], positionMs: Int, offsetMs: Int = 0) -> LyricCursorModel {
        guard !lines.isEmpty else { return LyricCursorModel(lineIndex: -1, wordIndex: -1, wordProgress: 0) }
        let target = positionMs + offsetMs
        if target < lines[0].startMs { return LyricCursorModel(lineIndex: -1, wordIndex: -1, wordProgress: 0) }

        var lo = 0
        var hi = lines.count - 1
        var lineIndex = 0
        while lo <= hi {
            let mid = (lo + hi) >> 1
            if lines[mid].startMs <= target {
                lineIndex = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }

        let line = lines[lineIndex]
        if line.words.isEmpty {
            let dur = max(1, line.endMs - line.startMs)
            let p = min(1.0, max(0.0, Double(target - line.startMs) / Double(dur)))
            return LyricCursorModel(lineIndex: lineIndex, wordIndex: -1, wordProgress: p)
        }

        var wordIdx = -1
        var wordProgress = 0.0
        for (i, w) in line.words.enumerated() {
            if target >= w.startMs {
                wordIdx = i
                let dur = max(1, w.endMs - w.startMs)
                wordProgress = min(1.0, max(0.0, Double(target - w.startMs) / Double(dur)))
            } else {
                break
            }
        }
        return LyricCursorModel(lineIndex: lineIndex, wordIndex: wordIdx, wordProgress: wordProgress)
    }
}
