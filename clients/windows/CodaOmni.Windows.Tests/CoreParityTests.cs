// Windows 原生端核心行为一致性回归自检（音质格式化、歌词解析与听歌报告统计）。

using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

void AssertEqual<T>(T actual, T expected, string label)
{
    if (!EqualityComparer<T>.Default.Equals(actual, expected))
    {
        throw new Exception($"断言失败 [{label}]：期望 {expected}，实际 {actual}");
    }
}

AssertEqual(FormatHelpers.FormatDuration(245_000), "4:05", "时长格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("lossless", 935_088), "无损 · 935.1 kbps", "无损码率格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("exhigh", 320_000), "极高 · 320 kbps", "320k 码率格式化");

var parsed = LyricParser.ParseLrc(
    "[00:00.00]作词：测试\n[00:10.00]第一句正文\n[00:15.00]第二句正文\n[00:20.00]第三句正文\n[00:25.00]第四句正文",
    "[00:10.05]First line"
);
AssertEqual(parsed.Count, 4, "过滤作词元数据行");
AssertEqual(parsed[0].Text, "第一句正文", "首行正文");
AssertEqual(parsed[0].Translation, "First line", "双语翻译对齐");
AssertEqual(LyricParser.FindActiveLineIndex(parsed, 16_000), 1, "二分定位当前歌词行");

var song = new SongItem { Id = "w1", SourceId = "local", Title = "测试曲目", ArtistText = "歌手A" };
var report = LocalLibraryService.BuildReport(new[]
{
    new ListeningRecordItem { SongKey = song.SongKey, Song = song, PlayedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), ListenedMs = 180_000, Completed = true }
}, 7);
AssertEqual(report.TotalPlays, 1, "报告播放次数");
AssertEqual(report.TotalMinutes, 3, "报告分钟数");

Console.WriteLine("[OK] CodaOmni.Windows 原生端全部 8 项核心行为回归测试通过。");
