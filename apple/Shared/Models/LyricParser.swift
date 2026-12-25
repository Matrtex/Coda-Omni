// Apple 全端共享多格式歌词解析器：支持 LRC、YRC、QRC、KRC、AMLL TTML 逐字、两阶段双语/罗马音对齐与逐字游标。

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
        filterMetadata: Bool = false
    ) -> [LyricLineModel] {
        var lines = parseAutoDetect(rawLrc)

        if let transRaw = translationLrc, !transRaw.isEmpty {
            let trans = parseAutoDetect(transRaw)
            lines = mergeAux(lines: lines, aux: trans, isTranslation: true)
        }
        if let romanRaw = romanizationLrc, !romanRaw.isEmpty {
            let roman = parseAutoDetect(romanRaw)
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
        if trimmed.contains("<") && trimmed.contains(">") && trimmed.contains(",") {
            let krcLines = parseKrc(trimmed)
            if !krcLines.isEmpty { return krcLines }
        }
        if trimmed.contains("](") && trimmed.contains(",") {
            let yrcLines = parseYrc(trimmed)
            if !yrcLines.isEmpty { return yrcLines }
        }
        if trimmed.contains("(") && trimmed.contains(")") && trimmed.contains(",") {
            let qrcLines = parseQrc(trimmed)
            if !qrcLines.isEmpty { return qrcLines }
        }
        return parseRawLrc(trimmed)
    }

    public static func parseYrc(_ yrcText: String) -> [LyricLineModel] {
        guard let lineRegex = try? NSRegularExpression(pattern: "^\\[(\\d+),(\\d+)\\](.*)$"),
              let wordRegex = try? NSRegularExpression(pattern: "\\((\\d+),(\\d+),\\d+\\)(.*?)(?=\\(\\d+,\\d+,\\d+\\)|$)") else {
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
                let wText = decodeHtmlEntities(body.substring(with: wm.range(at: 3)))
                if !wText.isEmpty {
                    words.append(LyricWordModel(text: wText, startMs: wStart, endMs: wStart + max(wDur, 1)))
                }
            }
            let (fullText, normalizedWords) = normalizeTrimmedWords(words)
            if fullText.isEmpty { continue }
            let endMs = max(startMs + max(durationMs, 1), normalizedWords.last?.endMs ?? (startMs + durationMs))

            lines.append(
                LyricLineModel(
                    id: "yrc-\(startMs)-\(lines.count)",
                    startMs: startMs,
                    endMs: endMs,
                    text: fullText,
                    words: normalizedWords
                )
            )
        }
        return lines.sorted { $0.startMs < $1.startMs }
    }

    public static func parseQrc(_ qrcText: String) -> [LyricLineModel] {
        guard let lineRegex = try? NSRegularExpression(pattern: "^\\[(\\d+),(\\d+)\\](.*)$"),
              let headerRegex = try? NSRegularExpression(pattern: "^\\[[a-zA-Z]+:"),
              let wordRegex = try? NSRegularExpression(pattern: "([\\s\\S]*?)\\((\\d+),(\\d+)\\)") else {
            return []
        }

        var candidates: [(startMs: Int, durationMs: Int, words: [LyricWordModel], fallback: String)] = []
        var hasQrcToken = false

        for rawLine in qrcText.components(separatedBy: .newlines) {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty || trimmed.hasPrefix("{") { continue }
            let nsLine = trimmed as NSString
            let fullRange = NSRange(location: 0, length: nsLine.length)
            if headerRegex.firstMatch(in: trimmed, range: fullRange) != nil { continue }
            guard let lm = lineRegex.firstMatch(in: trimmed, range: fullRange) else { continue }

            let startMs = Int(nsLine.substring(with: lm.range(at: 1))) ?? 0
            let durationMs = Int(nsLine.substring(with: lm.range(at: 2))) ?? 4000
            let bodyStr = nsLine.substring(with: lm.range(at: 3))
            let body = bodyStr as NSString

            var words: [LyricWordModel] = []
            for wm in wordRegex.matches(in: bodyStr, range: NSRange(location: 0, length: body.length)) {
                hasQrcToken = true
                let wText = decodeHtmlEntities(body.substring(with: wm.range(at: 1)))
                let wStart = Int(body.substring(with: wm.range(at: 2))) ?? startMs
                let wDur = Int(body.substring(with: wm.range(at: 3))) ?? 200
                if !wText.isEmpty {
                    words.append(LyricWordModel(text: wText, startMs: wStart, endMs: wStart + max(wDur, 1)))
                }
            }
            let fallback = words.isEmpty && !bodyStr.hasPrefix("(") && !bodyStr.hasPrefix("<")
                ? decodeHtmlEntities(bodyStr).trimmingCharacters(in: .whitespacesAndNewlines)
                : ""
            candidates.append((startMs, durationMs, words, fallback))
        }

        guard hasQrcToken else { return [] }
        var lines: [LyricLineModel] = []
        for item in candidates {
            if !item.words.isEmpty {
                let (fullText, normalizedWords) = normalizeTrimmedWords(item.words)
                if fullText.isEmpty { continue }
                let endMs = max(item.startMs + max(item.durationMs, 1), normalizedWords.last?.endMs ?? (item.startMs + item.durationMs))
                lines.append(
                    LyricLineModel(
                        id: "qrc-\(item.startMs)-\(lines.count)",
                        startMs: item.startMs,
                        endMs: endMs,
                        text: fullText,
                        words: normalizedWords
                    )
                )
            } else if !item.fallback.isEmpty {
                lines.append(
                    LyricLineModel(
                        id: "qrc-\(item.startMs)-\(lines.count)",
                        startMs: item.startMs,
                        endMs: item.startMs + max(item.durationMs, 1),
                        text: item.fallback
                    )
                )
            }
        }
        return lines.sorted { $0.startMs < $1.startMs }
    }

    public static func parseKrc(_ krcText: String) -> [LyricLineModel] {
        guard let lineRegex = try? NSRegularExpression(pattern: "^\\[(\\d+),(\\d+)\\](.*)$"),
              let wordRegex = try? NSRegularExpression(pattern: "<(\\d+),(\\d+),\\d+>([^<]*)") else {
            return []
        }

        var lines: [LyricLineModel] = []
        for rawLine in krcText.components(separatedBy: .newlines) {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty { continue }
            let nsLine = trimmed as NSString
            guard let lm = lineRegex.firstMatch(in: trimmed, range: NSRange(location: 0, length: nsLine.length)) else {
                continue
            }
            let startMs = Int(nsLine.substring(with: lm.range(at: 1))) ?? 0
            let durationMs = Int(nsLine.substring(with: lm.range(at: 2))) ?? 4000
            let bodyStr = nsLine.substring(with: lm.range(at: 3))
            let body = bodyStr as NSString

            var words: [LyricWordModel] = []
            let firstTagLoc = body.range(of: "<").location
            if firstTagLoc != NSNotFound && firstTagLoc > 0 {
                let lead = decodeHtmlEntities(body.substring(to: firstTagLoc))
                if !lead.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    words.append(LyricWordModel(text: lead, startMs: startMs, endMs: startMs + 1))
                }
            }
            for wm in wordRegex.matches(in: bodyStr, range: NSRange(location: 0, length: body.length)) {
                let offset = Int(body.substring(with: wm.range(at: 1))) ?? 0
                let wDur = Int(body.substring(with: wm.range(at: 2))) ?? 200
                let wText = decodeHtmlEntities(body.substring(with: wm.range(at: 3)))
                let ws = startMs + offset
                if words.count == 1 && firstTagLoc != NSNotFound && firstTagLoc > 0 && words[0].endMs == startMs + 1 && ws > startMs {
                    words[0] = LyricWordModel(text: words[0].text, startMs: startMs, endMs: ws)
                }
                if !wText.isEmpty {
                    words.append(LyricWordModel(text: wText, startMs: ws, endMs: ws + max(wDur, 1)))
                }
            }
            let (fullText, normalizedWords) = normalizeTrimmedWords(words)
            if fullText.isEmpty { continue }
            let endMs = max(startMs + max(durationMs, 1), normalizedWords.last?.endMs ?? (startMs + durationMs))
            lines.append(
                LyricLineModel(
                    id: "krc-\(startMs)-\(lines.count)",
                    startMs: startMs,
                    endMs: endMs,
                    text: fullText,
                    words: normalizedWords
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

            let (plain, normalizedWords): (String, [LyricWordModel]) = !words.isEmpty
                ? normalizeTrimmedWords(words)
                : (stripHtmlTags(pInner).trimmingCharacters(in: .whitespacesAndNewlines), [])
            if plain.isEmpty { continue }

            lines.append(
                LyricLineModel(
                    id: "ttml-\(startMs)-\(lines.count)",
                    startMs: startMs,
                    endMs: max(endMs, startMs + 100),
                    text: plain,
                    words: normalizedWords,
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

    private static func normalizeTrimmedWords(_ input: [LyricWordModel]) -> (String, [LyricWordModel]) {
        var words = input
        while let first = words.first, first.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            words.removeFirst()
        }
        while let last = words.last, last.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            words.removeLast()
        }
        guard !words.isEmpty else { return ("", []) }
        let firstTrimmed = words[0].text.replacingOccurrences(of: "^\\s+", with: "", options: .regularExpression)
        words[0] = LyricWordModel(text: firstTrimmed, startMs: words[0].startMs, endMs: words[0].endMs)
        let lastIdx = words.count - 1
        let lastTrimmed = words[lastIdx].text.replacingOccurrences(of: "\\s+$", with: "", options: .regularExpression)
        words[lastIdx] = LyricWordModel(text: lastTrimmed, startMs: words[lastIdx].startMs, endMs: words[lastIdx].endMs)
        return (words.map { $0.text }.joined(), words)
    }

    private static func extractXmlAttr(_ attrs: String, name: String) -> String? {
        guard let re = try? NSRegularExpression(pattern: "(?:^|\\s)\(NSRegularExpression.escapedPattern(for: name))\\s*=\\s*\"([^\"]*)\"", options: .caseInsensitive) else {
            return nil
        }
        let ns = attrs as NSString
        guard let m = re.firstMatch(in: attrs, range: NSRange(location: 0, length: ns.length)) else { return nil }
        return decodeHtmlEntities(ns.substring(with: m.range(at: 1)))
    }

    private static func decodeHtmlEntities(_ raw: String) -> String {
        guard raw.contains("&") else { return raw }
        return raw
            .replacingOccurrences(of: "&nbsp;", with: " ")
            .replacingOccurrences(of: "&apos;", with: "'")
            .replacingOccurrences(of: "&#39;", with: "'")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .replacingOccurrences(of: "&amp;", with: "&")
    }

    private static func stripHtmlTags(_ raw: String) -> String {
        decodeHtmlEntities(raw.replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression))
    }

    /// 两阶段邻域约束双轨对齐：先精确消费匹配，再在相邻辅助行时间边界内就近消费匹配。
    private static func mergeAux(lines: [LyricLineModel], aux: [LyricLineModel], isTranslation: Bool, toleranceMs: Int = 500) -> [LyricLineModel] {
        guard !lines.isEmpty, !aux.isEmpty else { return lines }
        let validAux = aux
            .filter { !$0.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && $0.text.trimmingCharacters(in: .whitespacesAndNewlines) != "//" }
            .sorted { $0.startMs < $1.startMs }
        guard !validAux.isEmpty else { return lines }

        var result = lines
        var usedMain = Array(repeating: false, count: result.count)
        for i in 0..<result.count {
            let existing = isTranslation ? result[i].translation : result[i].romanization
            if existing != nil && !(existing ?? "").isEmpty { usedMain[i] = true }
        }
        var usedAux = Array(repeating: false, count: validAux.count)

        func applyAux(_ mainIdx: Int, _ text: String) {
            let line = result[mainIdx]
            result[mainIdx] = LyricLineModel(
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

        for j in 0..<validAux.count {
            let auxItem = validAux[j]
            for i in 0..<result.count {
                if usedMain[i] { continue }
                if result[i].startMs == auxItem.startMs {
                    applyAux(i, auxItem.text)
                    usedMain[i] = true
                    usedAux[j] = true
                    break
                }
                if result[i].startMs > auxItem.startMs { break }
            }
        }

        for j in 0..<validAux.count where !usedAux[j] {
            let auxItem = validAux[j]
            var prevBound = Int.min
            if j > 0 {
                for p in stride(from: j - 1, through: 0, by: -1) where validAux[p].startMs < auxItem.startMs {
                    prevBound = validAux[p].startMs + 1
                    break
                }
            }
            var nextBound = Int.max
            if j + 1 < validAux.count {
                for n in (j + 1)..<validAux.count where validAux[n].startMs > auxItem.startMs {
                    nextBound = validAux[n].startMs - 1
                    break
                }
            }
            let lo = max(prevBound, auxItem.startMs - toleranceMs)
            let hi = min(nextBound, auxItem.startMs + toleranceMs)
            if lo > hi { continue }

            var bestIdx = -1
            var bestDiff = toleranceMs + 1
            for i in 0..<result.count where !usedMain[i] {
                let ms = result[i].startMs
                if ms < lo { continue }
                if ms > hi { break }
                let diff = abs(ms - auxItem.startMs)
                if diff < bestDiff {
                    bestDiff = diff
                    bestIdx = i
                }
            }
            if bestIdx >= 0 {
                applyAux(bestIdx, auxItem.text)
                usedMain[bestIdx] = true
                usedAux[j] = true
            }
        }
        return result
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

        var timeline: [(startMs: Int, text: String)] = []
        for rawLine in raw.components(separatedBy: .newlines) {
            let nsLine = rawLine as NSString
            let range = NSRange(location: 0, length: nsLine.length)
            let matches = regex.matches(in: rawLine, range: range)
            if matches.isEmpty { continue }

            let cleanText = decodeHtmlEntities(
                regex.stringByReplacingMatches(in: rawLine, range: range, withTemplate: "")
            ).trimmingCharacters(in: .whitespacesAndNewlines)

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
                timeline.append((startMs: startMs, text: cleanText))
            }
        }

        timeline.sort { $0.startMs < $1.startMs }
        var result: [LyricLineModel] = []
        for idx in 0..<timeline.count {
            let item = timeline[idx]
            if item.text.isEmpty { continue }
            var endMs = item.startMs + 5000
            for j in (idx + 1)..<timeline.count where timeline[j].startMs > item.startMs {
                endMs = max(item.startMs + 200, timeline[j].startMs)
                break
            }
            result.append(LyricLineModel(id: "l-\(item.startMs)-\(result.count)", startMs: item.startMs, endMs: endMs, text: item.text))
        }
        return result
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
