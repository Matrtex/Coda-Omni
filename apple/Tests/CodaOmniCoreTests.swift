// Apple 全端核心模块单元测试：覆盖音质格式化、LRC 歌词解析与二分定位、听歌报告与 JavaScriptCore 插件沙盒。

import XCTest

final class CodaOmniCoreTests: XCTestCase {
    func testFormattersParity() {
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 0), "0:00")
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 195_000), "3:15")
        XCTAssertEqual(MusicFormatters.formatDuration(ms: 3_661_000), "1:01:01")
        XCTAssertEqual(MusicFormatters.formatQualityLabel(quality: "lossless", bitrate: 999_000), "无损 · 999 kbps")
        XCTAssertEqual(MusicFormatters.formatQualityLabel(quality: "hires"), "Hi-Res")
    }

    func testLyricParserAndCursor() {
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
    }

    func testListeningReportAggregation() {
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
    }

    func testJavaScriptCorePluginSandbox() throws {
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
                host.sources.register({ id: 'mock-source', name: 'Mock' });
            }
        };
        """
        let runtime = try PluginSandboxRuntime(manifest: manifest, scriptSource: script)
        runtime.activate()

        XCTAssertEqual(runtime.registeredSourceIds, ["mock-source"])
        XCTAssertTrue(runtime.isHostAllowed("https://api.example.com/tracks"))
        XCTAssertTrue(runtime.isHostAllowed("https://music.test/play"))
        XCTAssertFalse(runtime.isHostAllowed("https://unauthorized.org/steal"))
    }
}
