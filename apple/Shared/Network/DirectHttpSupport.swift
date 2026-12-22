// Apple 全端原生网络传输底层工具：URLSession 请求、手动重定向、环回自签代理、Cookie 合并与通用 JSON 解析。

import CryptoKit
import Foundation

public struct DirectHttpResponse: Sendable {
    public let statusCode: Int
    public let statusText: String
    public let data: Data
    public let headers: [String: String]
    public let setCookies: String
    public let setCookieLines: [String]
    public let location: String?
    public let finalUrl: String

    public var text: String { String(data: data, encoding: .utf8) ?? "" }

    public func jsonObject() -> [String: Any]? {
        (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }
}

private final class NoRedirectSessionDelegate: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

private final class LoopbackInsecureDelegate: NSObject, URLSessionDelegate, URLSessionTaskDelegate {
    let followRedirects: Bool

    init(followRedirects: Bool) {
        self.followRedirects = followRedirects
    }

    func urlSession(
        _ session: URLSession,
        didReceive challenge: URLAuthenticationChallenge,
        completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void
    ) {
        let host = challenge.protectionSpace.host.lowercased()
        let isLoopback = host == "127.0.0.1" || host == "localhost" || host == "::1"
        if isLoopback,
           challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
           let trust = challenge.protectionSpace.serverTrust {
            completionHandler(.useCredential, URLCredential(trust: trust))
            return
        }
        completionHandler(.performDefaultHandling, nil)
    }

    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(followRedirects ? request : nil)
    }
}

public enum DirectHttp {
    public static let chromeUA =
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36"

    private static let sharedSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 12
        cfg.timeoutIntervalForResource = 25
        cfg.httpCookieAcceptPolicy = .never
        cfg.httpShouldSetCookies = false
        return URLSession(configuration: cfg)
    }()

    private static let noRedirectDelegate = NoRedirectSessionDelegate()
    private static let noRedirectSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 12
        cfg.timeoutIntervalForResource = 25
        cfg.httpCookieAcceptPolicy = .never
        cfg.httpShouldSetCookies = false
        return URLSession(configuration: cfg, delegate: noRedirectDelegate, delegateQueue: nil)
    }()

    private static let loopbackFollowDelegate = LoopbackInsecureDelegate(followRedirects: true)
    private static let loopbackFollowSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 12
        cfg.httpCookieAcceptPolicy = .never
        cfg.httpShouldSetCookies = false
        return URLSession(configuration: cfg, delegate: loopbackFollowDelegate, delegateQueue: nil)
    }()

    private static let loopbackNoRedirectDelegate = LoopbackInsecureDelegate(followRedirects: false)
    private static let loopbackNoRedirectSession: URLSession = {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 12
        cfg.httpCookieAcceptPolicy = .never
        cfg.httpShouldSetCookies = false
        return URLSession(configuration: cfg, delegate: loopbackNoRedirectDelegate, delegateQueue: nil)
    }()

    public static func urlEncode(_ raw: String) -> String {
        var allowed = CharacterSet.urlQueryAllowed
        allowed.remove(charactersIn: "+&=/?#")
        return raw.addingPercentEncoding(withAllowedCharacters: allowed) ?? raw
    }

    public static func get(
        _ urlStr: String,
        headers: [String: String] = [:],
        timeout: TimeInterval = 12,
        followRedirects: Bool = true
    ) async -> DirectHttpResponse? {
        await send(
            method: "GET",
            urlStr: urlStr,
            contentType: nil,
            body: nil,
            headers: headers,
            timeout: timeout,
            followRedirects: followRedirects,
            insecureLocalTls: false
        )
    }

    public static func postForm(
        _ urlStr: String,
        form: [String: String],
        headers: [String: String] = [:],
        timeout: TimeInterval = 12,
        followRedirects: Bool = true
    ) async -> DirectHttpResponse? {
        let encoded = form.map { "\(urlEncode($0.key))=\(urlEncode($0.value))" }.joined(separator: "&")
        return await send(
            method: "POST",
            urlStr: urlStr,
            contentType: "application/x-www-form-urlencoded; charset=utf-8",
            body: encoded.data(using: .utf8),
            headers: headers,
            timeout: timeout,
            followRedirects: followRedirects,
            insecureLocalTls: false
        )
    }

    public static func postJson(
        _ urlStr: String,
        payload: [String: Any],
        headers: [String: String] = [:],
        timeout: TimeInterval = 12
    ) async -> DirectHttpResponse? {
        guard let body = try? JSONSerialization.data(withJSONObject: payload) else { return nil }
        return await send(
            method: "POST",
            urlStr: urlStr,
            contentType: "application/json; charset=utf-8",
            body: body,
            headers: headers,
            timeout: timeout,
            followRedirects: true,
            insecureLocalTls: false
        )
    }

    public static func send(
        method: String,
        urlStr: String,
        contentType: String?,
        body: Data?,
        headers: [String: String],
        timeout: TimeInterval = 15,
        followRedirects: Bool = true,
        insecureLocalTls: Bool = false
    ) async -> DirectHttpResponse? {
        guard let url = URL(string: urlStr) else { return nil }
        var req = URLRequest(url: url, timeoutInterval: timeout)
        req.httpMethod = method.uppercased()
        let customUA = headers.first(where: { $0.key.lowercased() == "user-agent" })?.value
        req.setValue((customUA?.isEmpty == false) ? customUA : chromeUA, forHTTPHeaderField: "User-Agent")
        for (k, v) in headers where k.lowercased() != "user-agent" && !v.isEmpty {
            req.setValue(v, forHTTPHeaderField: k)
        }
        if let contentType, !headers.keys.contains(where: { $0.lowercased() == "content-type" }) {
            req.setValue(contentType, forHTTPHeaderField: "Content-Type")
        }
        req.httpBody = body

        let host = url.host?.lowercased() ?? ""
        let allowInsecure = insecureLocalTls && (host == "127.0.0.1" || host == "localhost" || host == "::1")
        let sess: URLSession
        if allowInsecure {
            sess = followRedirects ? loopbackFollowSession : loopbackNoRedirectSession
        } else {
            sess = followRedirects ? sharedSession : noRedirectSession
        }

        do {
            let (data, resp) = try await sess.data(for: req)
            guard let http = resp as? HTTPURLResponse else { return nil }
            var flatHeaders: [String: String] = [:]
            for (k, v) in http.allHeaderFields {
                if let ks = k as? String {
                    flatHeaders[ks.lowercased()] = "\(v)"
                }
            }
            let (cookieHeader, cookieLines) = extractSetCookies(from: http, url: url)
            let loc = http.value(forHTTPHeaderField: "Location")
            let finalUrl = http.url?.absoluteString ?? urlStr
            let statusText = HTTPURLResponse.localizedString(forStatusCode: http.statusCode)
            return DirectHttpResponse(
                statusCode: http.statusCode,
                statusText: statusText,
                data: data,
                headers: flatHeaders,
                setCookies: cookieHeader,
                setCookieLines: cookieLines,
                location: loc,
                finalUrl: finalUrl
            )
        } catch {
            return nil
        }
    }

    private static func extractSetCookies(from http: HTTPURLResponse, url: URL) -> (String, [String]) {
        var headerDict: [String: String] = [:]
        for (k, v) in http.allHeaderFields {
            if let ks = k as? String, let vs = v as? String {
                headerDict[ks] = vs
            }
        }
        let parsed = HTTPCookie.cookies(withResponseHeaderFields: headerDict, for: url)
        if !parsed.isEmpty {
            let pairs = parsed.map { "\($0.name)=\($0.value)" }
            let lines = parsed.map { c -> String in
                var line = "\(c.name)=\(c.value)"
                if !c.domain.isEmpty { line += "; Domain=\(c.domain)" }
                if !c.path.isEmpty { line += "; Path=\(c.path)" }
                return line
            }
            return (pairs.joined(separator: "; "), lines)
        }
        if let raw = http.value(forHTTPHeaderField: "Set-Cookie"), !raw.isEmpty {
            let firstPair = raw.split(separator: ";").first.map { String($0).trimmingCharacters(in: .whitespaces) } ?? ""
            return (firstPair, [raw])
        }
        return ("", [])
    }

    public static func mergeCookies(_ base: String, _ incoming: String) -> String {
        var order: [String] = []
        var map: [String: String] = [:]
        for src in [base, incoming] {
            for part in src.split(separator: ";") {
                let trimmed = part.trimmingCharacters(in: .whitespaces)
                guard let eq = trimmed.firstIndex(of: "=") else { continue }
                let k = String(trimmed[..<eq]).trimmingCharacters(in: .whitespaces)
                let v = String(trimmed[trimmed.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
                if k.isEmpty || v.isEmpty { continue }
                if map[k] == nil { order.append(k) }
                map[k] = v
            }
        }
        return order.compactMap { k in map[k].map { "\(k)=\($0)" } }.joined(separator: "; ")
    }

    public static func getCookieValue(_ cookie: String?, name: String) -> String? {
        guard let cookie, !cookie.isEmpty else { return nil }
        for part in cookie.split(separator: ";") {
            let trimmed = part.trimmingCharacters(in: .whitespaces)
            guard let eq = trimmed.firstIndex(of: "=") else { continue }
            let k = String(trimmed[..<eq]).trimmingCharacters(in: .whitespaces)
            let v = String(trimmed[trimmed.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
            if k.lowercased() == name.lowercased() && !v.isEmpty { return v }
        }
        return nil
    }

    public static func normalizeHttps(_ raw: String?) -> String? {
        guard let s = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty else { return nil }
        if s.hasPrefix("//") { return "https:\(s)" }
        if s.lowercased().hasPrefix("http://") { return "https://" + s.dropFirst(7) }
        return s
    }

    public static func cleanHtmlEntities(_ raw: String) -> String {
        raw.replacingOccurrences(of: "<[^>]+>", with: "", options: .regularExpression)
            .replacingOccurrences(of: "&nbsp;", with: " ")
            .replacingOccurrences(of: "&amp;", with: "&")
            .replacingOccurrences(of: "&apos;", with: "'")
            .replacingOccurrences(of: "&#39;", with: "'")
            .replacingOccurrences(of: "&quot;", with: "\"")
            .replacingOccurrences(of: "&lt;", with: "<")
            .replacingOccurrences(of: "&gt;", with: ">")
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func formatCnDate(ms: Int64) -> String {
        guard ms > 0 else { return "" }
        let date = Date(timeIntervalSince1970: TimeInterval(ms) / 1000.0)
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(secondsFromGMT: 8 * 3600) ?? .current
        let c = cal.dateComponents([.year, .month, .day], from: date)
        guard let y = c.year, let m = c.month, let d = c.day else { return "" }
        return "\(y)年\(m)月\(d)日"
    }

    public static func formatIsoDate(ms: Int64) -> String {
        guard ms > 0 else { return "" }
        let date = Date(timeIntervalSince1970: TimeInterval(ms) / 1000.0)
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(secondsFromGMT: 0) ?? .current
        let c = cal.dateComponents([.year, .month, .day], from: date)
        guard let y = c.year, let m = c.month, let d = c.day else { return "" }
        return String(format: "%04d-%02d-%02d", y, m, d)
    }

    public static func md5Hex(_ text: String, upper: Bool = false) -> String {
        let digest = Insecure.MD5.hash(data: Data(text.utf8))
        return digest.map { String(format: upper ? "%02X" : "%02x", $0) }.joined()
    }

    public static func sha256Hex(_ data: Data) -> String {
        let digest = SHA256.hash(data: data)
        return digest.map { String(format: "%02x", $0) }.joined()
    }
}

public func jsonStr(_ dict: [String: Any]?, _ key: String) -> String {
    guard let raw = dict?[key] else { return "" }
    if let s = raw as? String { return s.trimmingCharacters(in: .whitespacesAndNewlines) }
    if let i = raw as? Int { return String(i) }
    if let i64 = raw as? Int64 { return String(i64) }
    if let d = raw as? Double {
        return d.truncatingRemainder(dividingBy: 1) == 0 ? String(Int64(d)) : String(d)
    }
    return ""
}

public func jsonInt(_ dict: [String: Any]?, _ key: String, fallback: Int = 0) -> Int {
    guard let raw = dict?[key] else { return fallback }
    if let i = raw as? Int { return i }
    if let i64 = raw as? Int64 { return Int(i64) }
    if let d = raw as? Double { return Int(d) }
    if let s = raw as? String, let parsed = Int(s.trimmingCharacters(in: .whitespacesAndNewlines)) {
        return parsed
    }
    return fallback
}
