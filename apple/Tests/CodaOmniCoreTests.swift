// Apple 全端核心模块单元测试：覆盖音质格式化、LRC/YRC/TTML 逐字歌词解析、封面色板、听歌报告、JS 沙盒执行与 Bridge 协议解析。

import XCTest

private final class MockBridgeProtocol: URLProtocol {
    static var handler: ((URLRequest) throws -> (HTTPURLResponse, Data))?

    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }

    override func startLoading() {
        guard let handler = Self.handler else { return }
        do {
            let (resp, data) = try handler(request)
            client?.urlProtocol(self, didReceive: resp, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data)
            client?.urlProtocolDidFinishLoading(self)
        } catch {
            client?.urlProtocol(self, didFailWithError: error)
        }
    }

    override func stopLoading() {}
}

final class CodaOmniCoreTests: XCTestCase {
    func testFormattersParity() {
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 0), "0:00")
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 195_000), "3:15")
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 3_661_000), "1:01:01")
        XCTAssertEqual(MusicFormatters.formatQualityLabel(quality: "lossless", bitrate: 999_000), "无损 · 999 kbps")
        XCTAssertEqual(MusicFormatters.formatQualityLabel(quality: "hires"), "Hi-Res")

        // 验证紧凑评论数格式化。
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 0), "")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 42), "42")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 999), "999")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 1000), "999+")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 10_000), "1万")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 22_400), "2.2万")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 100_000), "10万+")
    }

    func testManualQualitySwitchRejectsTrialAndMismatchedQualityButAllowsLegacyResponses() {
        let target = AudioQualityTier(id: "HQ-Plus", title: "录音室", badge: "")
        func issue(_ id: String, trial: Bool = false) -> String? {
            let result = ResolvedAudioResult(url: "mock", qualityLabel: "录音室", isTrial: trial, qualityId: id)
            return result.qualitySwitchIssue(for: target)
        }
        XCTAssertNil(issue(""))
        XCTAssertNil(issue("HQ-Plus"))
        XCTAssertNotNil(issue("hq-plus"))
        XCTAssertNotNil(issue("standard"))
        XCTAssertNotNil(issue("HQ-Plus", trial: true))
        XCTAssertEqual(resolvedQualityId(["quality": NSNull()], requested: target.id), target.id)
        XCTAssertEqual(resolvedQualityId(["quality": " "], requested: target.id), target.id)
        XCTAssertEqual(resolvedQualityId(["qualityId": "high"], requested: target.id), "high")
        XCTAssertTrue(isTrialAudio(["trial": true]))
        XCTAssertTrue(isTrialAudio(["isTrial": true]))
        XCTAssertTrue(isTrialAudio(["status": "trial_only"]))
        XCTAssertFalse(isTrialAudio([:]))
    }

    func testTrackQualityOverridesProfileAndRetainsLockedTiers() {
        let items: [[String: Any]] = [
            ["quality": "HQ-Plus", "title": "录音室", "available": false, "reason": "需要会员"],
            ["id": "high", "label": "高清"],
            ["id": "HQ-Plus", "label": "重复档位"],
        ]
        let profile: [String: Any] = [
            "qualities": ["standard"], "defaultQuality": "standard", "supportsQualitySwitch": false,
        ]
        let result = parseTrackQualitiesDict([
            "items": items,
            "supportsQualitySwitch": true,
            "profile": profile,
        ], fallbackSourceId: "sample")
        XCTAssertEqual(result.menuQualities.map(\.id), ["HQ-Plus", "high"])
        XCTAssertEqual(result.menuQualities.first?.available, false)
        XCTAssertEqual(result.menuQualities.first?.reason, "需要会员")
        XCTAssertEqual(result.defaultQuality, "high")
        XCTAssertEqual(result.currentLabel(id: "high", fallback: "high · 320 kbps"), "高清 · 320 kbps")
        XCTAssertEqual(result.currentLabel(id: "high", fallback: "试听片段 · 30s"), "试听片段 · 30s")
    }

    func testOnlyDeclaredMultipleQualityTiersExpand() {
        let rows: [[String: Any]] = [["id": "Custom-X", "label": "原声"], ["id": "B", "selectable": false]]
        let profile: [String: Any] = ["qualities": rows]
        let result = parseTrackQualitiesDict(["qualities": [String](), "profile": profile], fallbackSourceId: "sample")
        XCTAssertEqual(result.menuQualities.count, 2)
        XCTAssertEqual(result.menuQualities.last?.selectable, false)
        XCTAssertEqual(result.defaultQuality, "Custom-X")
        let locked = parseTrackQualitiesDict(["supportsQualitySwitch": false, "profile": profile], fallbackSourceId: "sample")
        XCTAssertTrue(locked.menuQualities.isEmpty)
        let single = parseTrackQualitiesDict(["qualities": ["X"], "profile": profile], fallbackSourceId: "sample")
        XCTAssertTrue(single.menuQualities.isEmpty)
        XCTAssertTrue(parseTrackQualitiesDict([:], fallbackSourceId: "sample").menuQualities.isEmpty)
    }

    func testLrcYrcAndTtmlWordTimedParsing() {
        let raw = """
        [00:00.00]作词：测试作者
        [00:01.00]作曲：测试作曲
        [00:05.00]第一句歌词
        [00:10.50]第二句歌词
        [00:16.00]第三句歌词
        """
        let trans = "[00:05.10]First line\n[00:10.45]Second line"
        let parsed = LyricParser.parseLrc(raw, translationLrc: trans, filterMetadata: true)

        XCTAssertEqual(parsed.count, 3)
        XCTAssertEqual(parsed[0].text, "第一句歌词")
        XCTAssertEqual(parsed[0].translation, "First line")
        XCTAssertEqual(LyricParser.findActiveIndex(lines: parsed, positionMs: 4000), -1)
        XCTAssertEqual(LyricParser.findActiveIndex(lines: parsed, positionMs: 11_000), 1)
        XCTAssertEqual(LyricParser.findActiveIndex(lines: parsed, positionMs: 10_000, offsetMs: 600), 1)

        // 验证 YRC 逐字解析与游标定位
        let yrc = "[1000,2000](1000,500,0)晴(1500,500,0)天"
        let yrcParsed = LyricParser.parseAutoDetect(yrc)
        XCTAssertEqual(yrcParsed.count, 1)
        XCTAssertEqual(yrcParsed[0].words.count, 2)
        let cur = LyricParser.findCursor(lines: yrcParsed, positionMs: 1600)
        XCTAssertEqual(cur.lineIndex, 0)
        XCTAssertEqual(cur.wordIndex, 1)

        // 验证 AMLL TTML 对唱声部、翻译与罗马音解析
        let ttml = """
        <tt><body><div>
        <p begin="00:02.000" end="00:05.000" ttm:agent="v2">
          <span begin="00:02.000" end="00:03.000">君</span><span begin="00:03.000" end="00:05.000">の名は</span>
          <span ttm:role="x-translation">你的名字</span>
          <span ttm:role="x-roman">kimi no na wa</span>
        </p>
        </div></body></tt>
        """
        let ttmlParsed = LyricParser.parseAutoDetect(ttml)
        XCTAssertEqual(ttmlParsed.count, 1)
        XCTAssertEqual(ttmlParsed[0].text, "君の名は")
        XCTAssertEqual(ttmlParsed[0].translation, "你的名字")
        XCTAssertEqual(ttmlParsed[0].romanization, "kimi no na wa")
        XCTAssertTrue(ttmlParsed[0].isSecondaryAgent)
    }

    func testListeningReportAndSeededPalette() {
        let s1 = SongModel(id: "1", title: "A", artistText: "歌手甲")
        let s2 = SongModel(id: "2", title: "B", artistText: "歌手乙")
        let records = [
            ListeningRecordModel(song: s1, listenedMs: 120_000),
            ListeningRecordModel(song: s1, listenedMs: 180_000),
            ListeningRecordModel(song: s2, listenedMs: 60_000),
        ]
        let report = ListeningReportModel.build(from: records)
        XCTAssertEqual(report.totalPlays, 3)
        XCTAssertEqual(report.totalMinutes, 6)
        XCTAssertEqual(report.uniqueSongs, 2)
        XCTAssertEqual(report.topArtist, "歌手甲")

        XCTAssertEqual(ArtworkFluidPalette.seeded(for: s1.songKey), ArtworkFluidPalette.seeded(for: s1.songKey))
    }

    func testJavaScriptCorePluginSandboxExecution() throws {
        let manifest = PluginManifestModel(
            coda: 1,
            id: "unit-test-plugin",
            version: "1.0.0",
            main: "index.js",
            hosts: ["*.example.com", "music.test"]
        )
        let script = """
        module.exports = {
            activate: function(host) {
                var token = host.crypto.sha256('coda-omni');
                host.storage.set('token', token);
                host.sources.register({
                    id: 'mock-source',
                    capabilities: {
                        'search@1': {
                            searchSongs: function(kw) {
                                return { items: [{ id: 't1', title: kw + ' - ' + host.storage.get('token').slice(0, 6) }] };
                            }
                        },
                        'playback.audio@1': {
                            getAudioSource: function(song, q) {
                                return { url: 'https://music.test/' + song.id + '.' + q, quality: q };
                            }
                        }
                    }
                });
            }
        };
        """
        let runtime = try PluginSandboxRuntime(manifest: manifest, scriptSource: script)
        runtime.activate()

        XCTAssertEqual(runtime.registeredSourceIds, ["mock-source"])
        XCTAssertTrue(runtime.isHostAllowed("https://api.example.com/tracks"))
        XCTAssertFalse(runtime.isHostAllowed("http://127.0.0.1:4318/api/health"))

        let items = runtime.invokeSearchSongs(sourceId: "mock-source", keyword: "青花瓷")
        XCTAssertEqual(items.count, 1)
        let audio = runtime.invokeGetAudioSource(sourceId: "mock-source", songJson: "{\"id\":\"t1\"}", quality: "lossless")
        XCTAssertEqual(audio?["url"] as? String, "https://music.test/t1.lossless")
    }

    func testPurePluginZeroBuiltinAndJscZipSandbox() async throws {
        // 1. 零内置商业平台合规校验
        let storage = MemoryPluginStorage()
        let standalone = BridgeClient(baseUrl: "", storage: storage)
        let healthy = await standalone.checkHealth()
        XCTAssertFalse(healthy)
        let initialPlatforms = await standalone.fetchAuthSummary()
        XCTAssertEqual(initialPlatforms.count, 0)

        XCTAssertGreaterThan(PluginZipInstaller.compareSemver("0.2.0", "0.1.1"), 0)
        XCTAssertEqual(PluginZipInstaller.compareSemver("0.1.1", "0.1.1"), 0)
        XCTAssertLessThan(PluginZipInstaller.compareSemver("0.1.0", "0.1.1"), 0)

        let darkContrast = AdaptiveContrastPalette.resolve(luminance: 0.20)
        let lightContrast = AdaptiveContrastPalette.resolve(luminance: 0.78)
        XCTAssertFalse(darkContrast.isLightBackground)
        XCTAssertTrue(lightContrast.isLightBackground)

        // 2. 打包真实 .codaplugin ZIP 并验证 SHA-256、JavaScriptCore 沙盒密码学原语、业务能力与卸载全链路
        let manifestJson = ##"{"id":"demo-hub","name":{"zh-Hans":"演示云音乐"},"shortName":"演示","version":"1.0.0","entry":"main.js","icon":"assets/icon.png","brandColor":"#FA2D48","glyph":"D","order":10,"sources":[{"id":"demo-hub","name":"演示云音乐","shortName":"演示"}]}"##
        let mainJs = """
        exports.activate = function (coda) {
          var md5Val = coda.crypto.md5('hello', 'hex');
          var enc = coda.crypto.aes.encrypt('test1234', '0123456789abcdef', { mode: 'ecb', output: 'hex' });
          if (!enc || enc.length < 16) throw new Error('AES failed');
          coda.sources.register({
            id: 'demo-hub',
            capabilities: {
              'explore@1': {
                getRecommend: async function () {
                  return { tracks: [{ id: 't1', sourceId: 'demo-hub', title: 'JSC沙盒曲目', artists: ['测试歌手'], albumName: md5Val, durationMs: 210000 }], playlists: [], albums: [] };
                },
                getHotKeywords: async function () { return ['测试热词']; }
              },
              'search@1': {
                search: async function (q) {
                  return { items: [{ id: 's1', sourceId: 'demo-hub', title: '搜索:' + q.keyword, artists: ['测试歌手'], durationMs: 180000 }] };
                }
              },
              'auth@1': {
                webLoginUrl: 'https://example.invalid/login',
                webLoginTitle: '官方网页登录',
                createQr: async function () { return { key: 'demo-qr-key', url: 'https://example.invalid/qr/1', prompt: '请扫码' }; },
                checkLogin: async function () { return { status: 'waiting' }; },
                credentialLogin: async function (p) { return { credential: p.cookie, profile: { nickname: '沙盒听友' } }; },
                getProfile: async function () { return { nickname: '沙盒听友' }; }
              },
              'library@1': {
                getUserLibrary: async function () {
                  return { playlists: [{ id: 'p1', name: '我的沙盒歌单', groupName: '创建的歌单', isSubscribed: false, trackCount: 5 }], likedSongs: [] };
                }
              }
            }
          });
        };
        """
        let zipData = PluginZipInstaller.createStoredZip(entries: [
            "plugin.json": Data(manifestJson.utf8),
            "main.js": Data(mainJs.utf8),
            "assets/icon.png": Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
        ])
        let expectedSha = DirectHttp.sha256Hex(zipData)
        _ = try await standalone.pluginEngine.installPluginZipData(zipData, sha256: expectedSha)

        let platforms = await standalone.fetchAuthSummary()
        XCTAssertEqual(platforms.count, 1)
        XCTAssertEqual(platforms[0].sourceId, "demo-hub")
        XCTAssertTrue(platforms[0].supportsQr && platforms[0].supportsWebLogin && platforms[0].hasLibrary)
        XCTAssertNotNil(platforms[0].iconUrl)

        let rec = await standalone.fetchRecommendBundle()
        XCTAssertEqual(rec.tracks.first?.title, "JSC沙盒曲目")
        XCTAssertEqual(rec.tracks.first?.albumName, "5d41402abc4b2a76b9719d911017c592")

        let search = await standalone.aggregateSearchSongs(keyword: "测试")
        XCTAssertEqual(search.count, 1)

        let qr = await standalone.createQrLogin(sourceId: "demo-hub")
        XCTAssertEqual(qr?.key, "demo-qr-key")

        let nick = await standalone.cookieLogin(sourceId: "demo-hub", cookie: "demo_token=ok")
        XCTAssertEqual(nick, "沙盒听友")

        let userPls = await standalone.fetchSourcePlaylists(sourceId: "demo-hub")
        XCTAssertEqual(userPls.count, 1)

        let uninstalled = await standalone.uninstallPlugin("demo-hub")
        XCTAssertTrue(uninstalled)
        let afterPlatforms = await standalone.fetchAuthSummary()
        XCTAssertEqual(afterPlatforms.count, 0)
    }

    func testBridgeClientProtocolDecoding() async {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.protocolClasses = [MockBridgeProtocol.self]
        let session = URLSession(configuration: cfg)
        let client = BridgeClient(baseUrl: "http://mock.bridge.local", session: session)

        MockBridgeProtocol.handler = { req in
            let path = req.url?.path ?? ""
            let jsonObj: Any
            switch path {
            case "/api/health":
                jsonObj = ["ok": true]
            case "/api/recommend":
                jsonObj = [
                    "tracks": [["id": "rec-1", "sourceId": "m", "title": "推荐歌", "artists": [["name": "歌手"]]]],
                    "playlists": [[
                        "id": "pl-1",
                        "sourceId": "demo-a",
                        "sourceName": "演示平台",
                        "name": "每日歌曲推荐",
                        "coverUrl": "http://img.example.com/pl.jpg",
                        "copywriter": "每日专属",
                        "trackCount": 30,
                        "isPersonalized": true,
                    ]],
                    "albums": [[
                        "id": "alb-1",
                        "sourceId": "demo-a",
                        "name": "新碟测试",
                        "artistName": "歌手甲",
                        "coverUrl": "http://img.example.com/alb.jpg",
                        "publishDate": "2026-12",
                        "trackCount": 10,
                    ]],
                ]
            case "/api/sources/demo-a/library":
                jsonObj = [
                    "playlists": [[
                        "id": "upl-1",
                        "sourceId": "demo-a",
                        "sourceName": "演示平台",
                        "name": "我的歌单",
                        "trackCount": 18,
                    ]],
                ]
            case "/api/detail":
                jsonObj = [
                    "detail": [
                        "tracks": [["id": "d-1", "sourceId": "demo-a", "title": "歌单曲目一", "artists": "歌手丙"]],
                    ],
                ]
            case "/api/comments":
                jsonObj = [
                    "total": 22400,
                    "items": [[
                        "id": "c1",
                        "content": "真好听",
                        "likedCount": 9,
                        "timeStr": "2026年12月18日",
                        "user": ["nickname": "路人", "avatarUrl": "http://img.example.com/av.jpg"],
                    ]],
                ]
            default:
                jsonObj = [:]
            }
            let data = try JSONSerialization.data(withJSONObject: jsonObj)
            let resp = HTTPURLResponse(url: req.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!
            return (resp, data)
        }

        let healthy = await client.checkHealth()
        XCTAssertTrue(healthy)
        let bundle = await client.fetchRecommendBundle()
        XCTAssertEqual(bundle.tracks.first?.title, "推荐歌")
        XCTAssertEqual(bundle.playlists.first?.name, "每日歌曲推荐")
        XCTAssertEqual(bundle.playlists.first?.isPersonalized, true)
        XCTAssertEqual(bundle.playlists.first?.coverUrl, "https://img.example.com/pl.jpg")
        XCTAssertEqual(bundle.albums.first?.name, "新碟测试")
        XCTAssertEqual(bundle.albums.first?.artistName, "歌手甲")

        let userPls = await client.fetchSourcePlaylists(sourceId: "demo-a")
        XCTAssertEqual(userPls.first?.name, "我的歌单")
        XCTAssertEqual(userPls.first?.trackCount, 18)

        let detailTracks = await client.fetchPlaylistDetail(sourceId: "demo-a", playlistId: "pl-1", name: "每日歌曲推荐")
        XCTAssertEqual(detailTracks.first?.title, "歌单曲目一")

        let (comments, total) = await client.fetchCommentsWithTotal(song: bundle.tracks[0], sort: "hot")
        XCTAssertEqual(total, 22400)
        XCTAssertEqual(comments.first?.nickname, "路人")
        XCTAssertEqual(comments.first?.likedCount, 9)
        XCTAssertEqual(comments.first?.avatarUrl, "https://img.example.com/av.jpg")
        XCTAssertEqual(comments.first?.timeLabel, "2026年12月18日")
    }

    func testAuthorizationBoundToOriginalBridge() async throws {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.protocolClasses = [MockBridgeProtocol.self]
        let session = URLSession(configuration: cfg)
        let client = BridgeClient(baseUrl: "https://mock.bridge.invalid", session: session, storage: MemoryPluginStorage())
        let alternate = BridgeClient(baseUrl: "https://other.bridge.invalid", session: session, storage: MemoryPluginStorage())
        let endpoint = "https://auth.example.invalid/authorize"
        var activePlugin = "mock-plugin"
        var requests = 0
        var accept = true
        defer { MockBridgeProtocol.handler = nil }
        MockBridgeProtocol.handler = { req in
            let payload: [String: Any]
            switch req.url?.path {
            case "/api/health":
                payload = ["ok": true]
            case "/api/auth/summary":
                let source = ["id": "mock", "pluginId": activePlugin]
                let auth: [String: Any] = ["supported": true, "enabled": true, "webLoginAuthorizeUrl": endpoint]
                payload = ["platforms": [["source": source, "auth": auth]]]
            case "/api/sources/mock/auth/cookie":
                requests += 1
                XCTAssertEqual(req.httpMethod, "POST")
                XCTAssertNil(req.url?.query)
                XCTAssertNil(req.url?.fragment)
                payload = ["ok": accept, "loggedIn": accept, "profile": ["nickname": "模拟听友"]]
            default:
                XCTFail("授权触发了意外请求")
                payload = [:]
            }
            let response = HTTPURLResponse(url: req.url!, statusCode: 200, httpVersion: nil, headerFields: nil)!
            return (response, try JSONSerialization.data(withJSONObject: payload))
        }
        _ = await client.checkHealth()
        _ = await alternate.checkHealth()
        let summaries = await client.fetchAuthSummary()
        let platform = try XCTUnwrap(summaries.first)
        XCTAssertTrue(platform.supportsWebLogin)
        XCTAssertEqual(platform.webLoginAuthorizeUrl, endpoint)
        let switched = await alternate.cookieLogin(sourceId: "mock", cookie: "value", authorization: platform)
        XCTAssertNil(switched)
        activePlugin = "replacement"
        let replaced = await client.cookieLogin(sourceId: "mock", cookie: "value", authorization: platform)
        XCTAssertNil(replaced)
        XCTAssertEqual(requests, 0)
        activePlugin = "mock-plugin"
        let result = await client.cookieLogin(sourceId: "mock", cookie: "value", authorization: platform)
        XCTAssertEqual(result, "模拟听友")
        accept = false
        let rejected = await client.cookieLogin(sourceId: "mock", cookie: "value", authorization: platform)
        XCTAssertNil(rejected)
        XCTAssertEqual(requests, 2)
    }

    func testCommunityDiscoveryAndRealPluginContract() async throws {
        let jsd = "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/sample.codaplugin"
        let raw = "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/packages/sample.codaplugin"
        XCTAssertEqual(CommunityPluginDiscovery.deriveFallbackDownloadUrl(jsd), raw)
        XCTAssertEqual(CommunityPluginDiscovery.deriveFallbackDownloadUrl(raw), jsd)
        XCTAssertEqual(
            CommunityPluginDiscovery.normalizeHubOrDeepLink("codaomni://hub?url=https%3A%2F%2Fexample.invalid%2F"),
            "https://example.invalid/catalog.json"
        )

        let storage = MemoryPluginStorage()
        XCTAssertFalse(CommunityPluginDiscovery.isDisclaimerAccepted(storage))
        CommunityPluginDiscovery.setDisclaimerAccepted(storage, accepted: true)
        XCTAssertTrue(CommunityPluginDiscovery.isDisclaimerAccepted(storage))

        let manifestJson = ##"{"coda":1,"id":"real-contract","name":{"zh-Hans":"标准契约平台"},"version":"1.2.0","main":"main.js","brandColor":"#E60026","order":10,"sources":[{"id":"real-contract","shortName":{"zh-Hans":"契约"},"mark":{"glyph":"R","image":"assets/icon.png","palette":["#E60026"]}}]}"##
        let mainJs = """
        module.exports = {
          activate: function (coda) {
            var savedCookie = '';
            coda.sources.register({
              id: 'real-contract',
              capabilities: {
                'recommendations@1': {
                  getRecommendations: async function () {
                    return { songs: [{ id: 's100', title: '契约推荐曲', artists: ['歌手甲'], durationMs: 210000 }], playlists: [], albums: [] };
                  }
                },
                'search@1': {
                  searchSongs: async function (kw, lim, off) {
                    return { items: [{ id: 's200', title: kw + '#' + lim + ':' + off, artists: ['歌手乙'], durationMs: 200000 }] };
                  }
                },
                'playback.audio@1': {
                  getTrackQualities: async function () {
                    return ['HQ-Plus', { id: 'high', label: '高清' }];
                  },
                  getAudioSource: async function (song, q) {
                    return { url: 'https://cdn.example.invalid/' + song.id + '.' + q + '.flac', quality: q, bitrate: 999000, isTrial: false };
                  }
                },
                'coda.comments@1': {
                  getComments: async function (song, sort, off, lim) {
                    return { total: 12800, items: [{ id: 'c1', content: sort + ':' + song.id + ':' + lim, likedCount: 88, user: { nickname: '听友丙' } }] };
                  }
                },
                'catalog@1': {
                  getPlaylistDetail: async function (entity) {
                    return { tracks: [{ id: 'p1', title: '歌单曲:' + entity.id, artists: ['歌手丁'], durationMs: 180000 }] };
                  }
                },
                'auth@1': {
                  createQr: async function (ch) { return { key: 'qr-' + (ch || 'default'), url: 'https://example.invalid/qr' }; },
                  checkLogin: async function (key) { return { status: 'confirmed', nickname: '扫码听友', credentials: { cookie: 'SID=' + key } }; },
                  restoreSession: function (creds) { savedCookie = (creds && creds.cookie) || ''; },
                  getProfile: async function (creds) {
                    var ck = (creds && creds.cookie) || savedCookie;
                    return ck ? { id: 'u9', nickname: '用户:' + ck } : null;
                  }
                }
              }
            });
          }
        };
        """
        let zipData = PluginZipInstaller.createStoredZip(entries: [
            "plugin.json": Data(manifestJson.utf8),
            "main.js": Data(mainJs.utf8),
            "assets/icon.png": Data([0x89, 0x50, 0x4E, 0x47]),
        ])
        let engine = LocalPluginEngine(storage: storage)
        let rec = try await engine.installPluginZipData(zipData)
        XCTAssertEqual(rec.shortName, "契约")
        XCTAssertEqual(rec.glyph, "R")

        let bundle = await engine.fetchRecommendBundle()
        XCTAssertEqual(bundle.tracks.first?.title, "契约推荐曲")

        let found = await engine.searchSongs(keyword: "青花瓷", sourceId: "real-contract", limit: 20)
        XCTAssertEqual(found.first?.title, "青花瓷#20:0")

        let qualities = await engine.getTrackQualities(song: found[0])
        XCTAssertEqual(qualities.menuQualities.map(\.id), ["HQ-Plus", "high"])
        let custom = await engine.resolveAudio(song: found[0], quality: "HQ-Plus", allowQualityDowngrade: false)
        XCTAssertEqual(custom?.qualityId, "HQ-Plus")

        let audio = await engine.resolveAudio(song: found[0], quality: "lossless")
        XCTAssertEqual(audio?.url, "https://cdn.example.invalid/s200.lossless.flac")

        let (cmts, total) = await engine.fetchCommentsWithTotal(song: found[0], sort: "latest")
        XCTAssertEqual(total, 12800)
        XCTAssertTrue(cmts.first?.content.hasPrefix("latest:s200:") == true)

        let plSongs = await engine.fetchPlaylistDetail(sourceId: "real-contract", playlistId: "pl-99")
        XCTAssertEqual(plSongs.first?.title, "歌单曲:pl-99")

        let qr = await engine.createQrLogin(sourceId: "real-contract", channel: "wx")
        XCTAssertEqual(qr?.key, "qr-wx")
        let poll = await engine.pollQrLogin(sourceId: "real-contract", key: "qr-wx")
        XCTAssertEqual(poll?.status, "confirmed")
        XCTAssertEqual(poll?.nickname, "用户:SID=qr-wx")
    }
}
