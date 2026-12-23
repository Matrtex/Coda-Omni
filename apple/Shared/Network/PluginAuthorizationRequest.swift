// 插件授权请求及回调校验，仅在当前登录会话中接收一次性状态对应的凭据。

import Foundation

struct PluginAuthorizationRequest {
    static let callbackScheme = "codaomni-auth"
    static let lifetime: TimeInterval = 300
    private static let formCharacters = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789*_.%+~-")

    enum Outcome: Equatable {
        case authorized(String)
        case cancelled
        case expired
        case invalid
    }

    let url: URL
    let state: String
    private let expiresAt: Date

    static func endpoint(_ raw: String?) -> URL? {
        guard let raw, raw.utf8.count <= 8192,
              raw.rangeOfCharacter(from: .whitespacesAndNewlines) == nil,
              raw.rangeOfCharacter(from: .controlCharacters) == nil,
              !raw.contains("\\"), !raw.contains("#"),
              let components = URLComponents(string: raw),
              components.scheme?.lowercased() == "https",
              components.user == nil, components.password == nil,
              let url = components.url, let host = url.host, !host.isEmpty,
              !host.contains("%"), (1...65535).contains(components.port ?? 443)
        else { return nil }
        let authority = raw.dropFirst("https://".count).prefix { $0 != "/" && $0 != "?" }
        let expected = host + (components.port.map { ":\($0)" } ?? "")
        guard authority.lowercased() == expected.lowercased() else { return nil }
        return url
    }

    init?(address: String?, now: Date = Date()) {
        guard let endpoint = Self.endpoint(address),
              var components = URLComponents(url: endpoint, resolvingAgainstBaseURL: false)
        else { return nil }
        var random = SystemRandomNumberGenerator()
        let nonce = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: .min ... .max, using: &random)) }.joined()
        components.fragment = "state=\(nonce)&client=native"
        guard let url = components.url else { return nil }
        self.url = url
        state = nonce
        expiresAt = now.addingTimeInterval(Self.lifetime)
    }

    func outcome(for callback: URL, now: Date = Date()) -> Outcome {
        guard now < expiresAt else { return .expired }
        // 比对完整前缀，不允许路径、查询串、端口或用户信息参与回调。
        let raw = callback.absoluteString
        let prefix = "\(Self.callbackScheme)://complete#"
        guard raw.utf8.count <= 3 * 8192 + 128, raw.hasPrefix(prefix) else { return .invalid }
        let fragment = raw.dropFirst(prefix.count)
        let pairs = fragment.split(separator: "&", omittingEmptySubsequences: false)
        guard pairs.count == 2, !fragment.contains("#") else { return .invalid }
        var fields: [String: String] = [:]
        for pair in pairs {
            let pieces = pair.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
            guard pieces.count == 2 else { return .invalid }
            let key = String(pieces[0])
            guard fields[key] == nil, !pieces[1].isEmpty,
                  pieces[1].unicodeScalars.allSatisfy({ Self.formCharacters.contains($0) }),
                  let value = pieces[1].replacingOccurrences(of: "+", with: " ").removingPercentEncoding
            else { return .invalid }
            fields[key] = value
        }
        guard fields["state"] == state else { return .invalid }
        if fields["error"] == "cancelled" { return .cancelled }
        guard let credential = fields["credential"], !credential.isEmpty, credential.utf8.count <= 8192,
              credential.rangeOfCharacter(from: .controlCharacters) == nil,
              !credential.contains("\u{FFFD}"),
              credential.trimmingCharacters(in: .whitespacesAndNewlines) == credential
        else { return .invalid }
        return .authorized(credential)
    }
}
