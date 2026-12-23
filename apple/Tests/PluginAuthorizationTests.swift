// 插件授权协议测试，覆盖回调约束、会话超时、校验拒绝与本地插件绑定。

import XCTest

final class PluginAuthorizationTests: XCTestCase {
    private let endpoint = "https://auth.example.invalid/grant?locale=zh"

    func testManualHints() {
        func safeHint(_ text: String) -> String? {
            PlatformAccountSummary(sourceId: "demo", name: "授权测试", shortName: "测试", webLoginHint: text).manualLoginHint
        }
        XCTAssertEqual(safeHint("插件尚未配置授权页"), "插件尚未配置授权页")
        for legacy in ["按 F12 继续", "粘贴到控制台", "执行命令", "Open DevTools"] {
            XCTAssertNil(safeHint(legacy))
        }
    }

    func testRequestAndCallback() throws {
        let now = Date()
        let request = try XCTUnwrap(PluginAuthorizationRequest(address: endpoint, now: now))
        let another = try XCTUnwrap(PluginAuthorizationRequest(address: endpoint))
        XCTAssertNotEqual(request.state, another.state)
        XCTAssertEqual(request.state.utf8.count, 32)
        XCTAssertTrue(request.state.allSatisfy { "0123456789abcdef".contains($0) })
        XCTAssertEqual(request.url.absoluteString, "\(endpoint)#state=\(request.state)&client=native")

        let prefix = "codaomni-auth://complete#state=\(request.state)&"
        let callback = try XCTUnwrap(URL(string: prefix + "credential=a%2Bb%3D%26c+d%23e"))
        XCTAssertEqual(request.outcome(for: callback), .authorized("a+b=&c d#e"))
        XCTAssertEqual(another.outcome(for: callback), .invalid)
        XCTAssertEqual(request.outcome(for: callback, now: now.addingTimeInterval(300)), .expired)
        let cancelled = try XCTUnwrap(URL(string: prefix + "error=cancelled"))
        XCTAssertEqual(request.outcome(for: cancelled), .cancelled)
    }

    func testRejectInvalidAddressOrCallback() throws {
        for address in [
            "", "http://example.invalid/grant", "https:///grant", "https://host.invalid:99999",
            "https://name:secret@host.invalid/", "https://host.invalid#state=other",
            "https://host.invalid/#", "https://host.invalid\\@attacker.invalid/",
            "file:///local", "https://host.invalid/ a", "javascript:void(0)"
        ] {
            XCTAssertNil(PluginAuthorizationRequest(address: address))
        }
        let request = try XCTUnwrap(PluginAuthorizationRequest(address: endpoint))
        let state = "state=\(request.state)"
        let prefix = "codaomni-auth://complete"
        for value in [
            "other://complete#\(state)&credential=value",
            "\(prefix).invalid#\(state)&credential=value",
            "\(prefix)/#\(state)&credential=value",
            "\(prefix)?credential=value#\(state)",
            "\(prefix)#credential=value",
            "\(prefix)#\(state)&\(state)",
            "\(prefix)#\(state)&credential=a&credential=b",
            "\(prefix)#\(state)&credential=a&error=cancelled",
            "\(prefix)#\(state)&error=failure",
            "\(prefix)#\(state)&credential=",
            "\(prefix)#\(state)&credential=+",
            "\(prefix)#\(state)&credential=abc%0D%0Adef",
            "\(prefix)#\(state)&credential=abc%00def",
            "\(prefix)#\(state)&credential=%FF",
            "\(prefix)#\(state)&credential=" + String(repeating: "a", count: 8193)
        ] {
            let url = try XCTUnwrap(URL(string: value))
            XCTAssertEqual(request.outcome(for: url), .invalid)
        }
    }

    func testAuthorizedPluginSession() async throws {
        let storage = MemoryPluginStorage()
        let client = BridgeClient(baseUrl: "", storage: storage)
        let manifest = #"{"coda":1,"id":"demo-auth","version":"1.0.0","main":"main.js","name":"授权测试","sources":[{"id":"demo-auth"}]}"#
        let script = """
        module.exports.activate = function(coda) {
          coda.sources.register({ id: 'demo-auth', capabilities: {
            'auth@1': {
              webLoginAuthorizeUrl: '\(endpoint)',
              async validate(input) {
                if (input.cookie === 'throw') throw new Error('未验证');
                if (input.cookie === 'numeric') return 1;
                if (input.cookie === 'empty') return null;
                return input.cookie === 'ok' || input.cookie === 'restore-error' || input.cookie === 'restore-denied';
              },
              restoreSession(input) {
                if (input.cookie === 'restore-denied') return { ok: false };
                if (input.cookie === 'restore-error') throw new Error('恢复失败');
              },
              getProfile() { return { nickname: '已授权听友' }; }
            }
          }});
        };
        """
        let archive = PluginZipInstaller.createStoredZip(entries: [
            "plugin.json": Data(manifest.utf8), "main.js": Data(script.utf8)
        ])
        _ = try await client.pluginEngine.installPluginZipData(archive)
        defer { _ = client.pluginEngine.uninstallPlugin("demo-auth") }
        let summaries = await client.fetchAuthSummary()
        let platform = try XCTUnwrap(summaries.first)
        XCTAssertTrue(platform.supportsWebLogin)
        XCTAssertNil(platform.webLoginUrl)
        XCTAssertEqual(platform.webLoginAuthorizeUrl, endpoint)
        for credential in ["throw", "no", "empty", "numeric", "restore-error", "restore-denied"] {
            let result = await client.cookieLogin(sourceId: "demo-auth", cookie: credential, authorization: platform)
            XCTAssertNil(result)
            XCTAssertNil(storage.getString("coda_plugin_auth_demo-auth"))
        }
        let result = await client.cookieLogin(sourceId: "demo-auth", cookie: "ok", authorization: platform)
        XCTAssertEqual(result, "已授权听友")
        XCTAssertNotNil(storage.getString("coda_plugin_auth_demo-auth"))
        XCTAssertTrue(client.pluginEngine.togglePlatform(sourceId: "demo-auth", enabled: false))
        let disabled = await client.cookieLogin(sourceId: "demo-auth", cookie: "ok", authorization: platform)
        XCTAssertNil(disabled)
    }
}
