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

        // 验证紧凑评论数格式化与 6 档统一音质定义
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 0), "")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 42), "42")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 999), "999")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 1000), "999+")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 10_000), "1万")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 22_400), "2.2万")
        XCTAssertEqual(MusicFormatters.formatCommentCountCompact(total: 100_000), "10万+")

        XCTAssertEqual(AudioQualityTier.allTiers.count, 6)
        XCTAssertEqual(AudioQualityTier.allTiers.first?.id, "jymaster")
        XCTAssertEqual(AudioQualityTier.allTiers.last?.id, "standard")
        XCTAssertTrue(AudioQualityTier.allTiers.contains { $0.id == "lossless" && $0.badge == "FLAC" })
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
                        "sourceId": "netease",
                        "sourceName": "网易云音乐",
                        "name": "每日歌曲推荐",
                        "coverUrl": "http://img.example.com/pl.jpg",
                        "copywriter": "每日专属",
                        "trackCount": 30,
                        "isPersonalized": true,
                    ]],
                    "albums": [[
                        "id": "alb-1",
                        "sourceId": "netease",
                        "name": "新碟测试",
                        "artistName": "歌手甲",
                        "coverUrl": "http://img.example.com/alb.jpg",
                        "publishDate": "2026-12",
                        "trackCount": 10,
                    ]],
                ]
            case "/api/sources/netease/library":
                jsonObj = [
                    "playlists": [[
                        "id": "upl-1",
                        "sourceId": "netease",
                        "sourceName": "网易云音乐",
                        "name": "我的歌单",
                        "trackCount": 18,
                    ]],
                ]
            case "/api/detail":
                jsonObj = [
                    "detail": [
                        "tracks": [["id": "d-1", "sourceId": "netease", "title": "歌单曲目一", "artists": "歌手丙"]],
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

        let userPls = await client.fetchSourcePlaylists(sourceId: "netease")
        XCTAssertEqual(userPls.first?.name, "我的歌单")
        XCTAssertEqual(userPls.first?.trackCount, 18)

        let detailTracks = await client.fetchPlaylistDetail(sourceId: "netease", playlistId: "pl-1", name: "每日歌曲推荐")
        XCTAssertEqual(detailTracks.first?.title, "歌单曲目一")

        let (comments, total) = await client.fetchCommentsWithTotal(song: bundle.tracks[0], sort: "hot")
        XCTAssertEqual(total, 22400)
        XCTAssertEqual(comments.first?.nickname, "路人")
        XCTAssertEqual(comments.first?.likedCount, 9)
        XCTAssertEqual(comments.first?.avatarUrl, "https://img.example.com/av.jpg")
        XCTAssertEqual(comments.first?.timeLabel, "2026年12月18日")
    }
}
