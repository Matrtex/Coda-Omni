// 用本机模拟响应验证插件音质目录、弹层更新和手动切换约束，不访问媒体地址。

using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.Views.Shell;

namespace CodaOmni.Windows.Tests;

public static class PlaybackQualityTests
{
    public static async Task<int> RunAsync()
    {
        var passed = 0;
        void Check(bool ok, string label)
        {
            if (!ok) throw new InvalidOperationException(label);
            passed++;
        }

        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var origin = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(origin + "/");
        listener.Start();
        var client = new BridgeClient(origin);
        var song = new SongItem { Id = "demo", SourceId = "source" };
        async Task<T> Reply<T>(Task<T> request, object response)
        {
            var context = await listener.GetContextAsync().WaitAsync(TimeSpan.FromSeconds(3));
            context.Response.Close(JsonSerializer.SerializeToUtf8Bytes(response), false);
            return await request;
        }

        var profile = new { qualities = new[] { new { id = "fixed", label = "原始流" } }, supportsQualitySwitch = false };
        var dynamicList = await Reply(client.FetchTrackQualitiesAsync(song), new
        {
            supportsQualitySwitch = true,
            profile,
            qualities = new object[]
            {
                new { id = "Studio", label = "录音室", badge = "HD" },
                new { id = "band", label = "现场", available = false, reason = "该曲未提供" },
                new { id = "original", label = "原版", selectable = false, reason = "仅限设备播放" },
                new { id = "Studio", label = "重复" },
            },
        });
        Check(dynamicList.Qualities.Select(q => q.Id).SequenceEqual(["Studio", "band", "original"]), "保留单曲目录与顺序");
        var fallback = await Reply(client.FetchTrackQualitiesAsync(song), new { qualities = Array.Empty<object>(), profile });
        Check(fallback.Qualities is [{ Id: "fixed", Selectable: false }], "仅静态目录时遵守只读声明");
        var custom = await Reply(client.FetchTrackQualitiesAsync(song), new
        {
            qualities = new[] { new { id = "Mix" }, new { id = "mix" } },
        });
        Check(custom.Qualities.Select(q => q.Id).SequenceEqual(["Mix", "mix"]), "自定义档位保留大小写");
        var empty = await Reply(client.FetchTrackQualitiesAsync(song), new { });
        Check(empty.Qualities.Count == 0, "缺少声明时不得生成通用档位");

        var response = new { audio = new { url = "https://example.invalid/demo", quality = "higher", bitrate = 192000 } };
        var automatic = await Reply(client.ResolveAudioDetailedAsync(song, "Studio"), response);
        Check(automatic.QualityId == "higher" && automatic.QualityLabel == "较高 · 192 kbps", "起播回显实际档位及码率");
        var downgraded = await Reply(client.ResolveAudioDetailedAsync(song, "Studio", false), response);
        Check(!downgraded.IsPlayable && downgraded.Reason == "quality_unsupported", "手动切换拒绝降档");
        var trial = await Reply(client.ResolveAudioDetailedAsync(song, "higher", false), new { response.audio, status = "trial_only" });
        Check(!trial.IsPlayable && trial.Reason == "trial_only", "手动切换不以试听片段替换当前流");
        var exact = await Reply(client.ResolveAudioDetailedAsync(song, "higher", false), response);
        Check(exact.IsPlayable && exact.QualityId == "higher", "手动切换允许平台确认的目标档位");

        // 冲突目录与占位 ID：actualQuality 降档、试听优先、higher 不被目录「官方试听预览」覆盖，且占位 ID 不外露。
        var conflictQualities = new[]
        {
            new { id = "alac", label = "无损" },
            new { id = "higher", label = "官方试听预览" },
            new { id = "custom-raw", label = "custom-raw" },
            new { id = "custom-studio", label = "录音室母带" },
        };
        var parsedConflict = await Reply(client.FetchTrackQualitiesAsync(song), new { qualities = conflictQualities });
        Check(parsedConflict.Qualities.First(q => q.Id == "custom-raw").Label == "未知音质", "WPF 目录不暴露原始占位 ID");
        var actualDowngrade = await Reply(client.ResolveAudioDetailedAsync(song, "alac"), new
        {
            availableQualities = conflictQualities,
            audio = new { url = "https://example.invalid/hq", quality = "alac", actualQuality = "aac-256", bitrate = 256000 },
        });
        Check(actualDowngrade.QualityLabel == "高质量 · 256 kbps", "actualQuality 降档优先于逻辑档与目录");
        var higherNoTrial = await Reply(client.ResolveAudioDetailedAsync(song, "higher"), new
        {
            availableQualities = conflictQualities,
            audio = new { url = "https://example.invalid/higher", quality = "higher", isTrial = false },
        });
        Check(higherNoTrial.QualityLabel == "较高", "无试听标志时 higher 不被目录试听文案覆盖");
        var trialOverrides = await Reply(client.ResolveAudioDetailedAsync(song, "alac"), new
        {
            status = "trial_only",
            sourceName = "演示源",
            availableQualities = conflictQualities,
            audio = new { url = "https://example.invalid/trial", quality = "alac", actualQuality = "alac", isTrial = true },
        });
        Check(trialOverrides.QualityLabel == "演示源 · 试听", "试听标志优先于 actualQuality 与回执档");
        Check(
            FormatHelpers.ResolveDisplayQualityLabel("custom-raw", null, false, null, parsedConflict.Qualities) == "未知音质",
            "未知档且目录为占位 ID 时收敛为未知音质");
        Check(
            FormatHelpers.ResolveDisplayQualityLabel("custom-studio", null, false, null, parsedConflict.Qualities) == "录音室母带",
            "未知档回退有效非占位目录标签");

        var data = Directory.CreateTempSubdirectory("coda-quality-");
        try
        {
            var store = new LocalLibraryService(data.FullName);
            store.SaveSettings(new WindowsAppSettings { PreferredQuality = "Studio" });
            Check(store.LoadSettings().PreferredQuality == "Studio", "自定义音质重启后仍可匹配");
        }
        finally { data.Delete(recursive: true); }

        // 复用 WindowsViewTests 已启动的 WPF 消息循环和主题资源。
        Application.Current.Dispatcher.VerifyAccess();
        var picker = new QualityPickerPopover();
        var panel = (StackPanel)picker.FindName("OptionsPanel");
        picker.Open("Studio", false, instant: true, options: dynamicList.Qualities);
        var rows = panel.Children.Cast<Button>().ToList();
        Check(picker.IsOpen && rows.Count == 3 && rows[0].IsEnabled, "按插件返回数显示菜单");
        Check(!rows[1].IsEnabled && !rows[2].IsEnabled && (string)rows[2].ToolTip == "仅限设备播放",
            "禁用与只读档位保留原因");
        picker.Open("fixed", true, instant: true, options: fallback.Qualities);
        Check(panel.Children.Count == 1 && !panel.Children[0].IsEnabled, "展开期间收到新目录立即更新");
        picker.Open("", false, instant: true, options: empty.Qualities);
        Check(!picker.IsOpen && panel.Children.Count == 0 && picker.Visibility == Visibility.Collapsed,
            "插件不再提供目录时关闭菜单");

        // M-4: 分段票据识别、撤销/失效严禁悄悄回退 WPF MediaPlayer，并按封闭分类上报失败原因。
        var segUri = new Uri("http://127.0.0.1:41234/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8");
        var ordinaryUri = new Uri("http://127.0.0.1:41234/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef");
        Check(RustAudioSession.IsSegmentedStreamUri(segUri), "合法回环 32 位十六进制分段票据应被识别");
        Check(!RustAudioSession.IsSegmentedStreamUri(ordinaryUri), "普通代理票据不应误判为分段流");
        Check(!RustAudioSession.IsSegmentedStreamUri(new Uri("http://127.0.0.1:41234/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8?x=1")),
            "带查询参数的分段地址应拒绝识别");
        Check(!RustAudioSession.IsSegmentedStreamUri(new Uri("https://127.0.0.1:41234/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8")),
            "非 HTTP 回环分段地址应拒绝识别");

        var engine = new NativeAudioEngine();
        engine.SetQueue([song], 0);
        var failedMessages = new List<string>();
        engine.PlaybackFailed += msg => failedMessages.Add(msg);

        // 1. 原生分段会话终止/撤销后绝不回退 WPF MediaPlayer，应清除已撤销票据并上报具体失败分类。
        engine.HandleNativeTerminalFailure(
            segUri,
            new RustAudioSession.FailureSnapshot(
                RustAudioSession.FailureStage.Fetch,
                RustAudioSession.FailureReason.Timeout,
                segment: 3),
            12_000);
        Check(!engine.HasSystemPlayerForTest && !engine.IsPlaying && engine.CurrentSourceForTest is null,
            "分段流原生失败后严禁回退 WPF MediaPlayer 且须清除已撤销票据");
        Check(failedMessages.Count == 1
            && failedMessages[0] == "分段音频播放失败 [stage=Fetch reason=Timeout segment=3]"
            && !failedMessages[0].Contains("0123456789abcdef", StringComparison.Ordinal),
            "分段失败上报须包含封闭分类且不泄露票据");

        // 2. 票据撤销后再次点击播放/暂停不得复播失效票据或拉起 WPF MediaPlayer。
        engine.TogglePlayPause();
        Check(!engine.HasSystemPlayerForTest && !engine.IsPlaying, "失效分段票据清除后 TogglePlayPause 不得拉起 MediaPlayer");

        // 3. 无原生失败详情（如撤销/空快照）也必须按封闭分类上报，且解码帧差信息完整保留。
        engine.HandleNativeTerminalFailure(
            segUri,
            new RustAudioSession.FailureSnapshot(
                RustAudioSession.FailureStage.Decode,
                RustAudioSession.FailureReason.FrameMismatch,
                segment: 5,
                frameDelta: -4096),
            20_000);
        Check(!engine.HasSystemPlayerForTest
            && failedMessages.Last() == "分段音频播放失败 [stage=Decode reason=FrameMismatch segment=5 frame_delta=-4096]",
            "分段解码帧差失败分类应完整上报");

        engine.HandleNativeTerminalFailure(segUri, null, 0);
        Check(!engine.HasSystemPlayerForTest
            && failedMessages.Last() == "分段音频播放失败 [stage=Output reason=Rejected]",
            "缺少细粒度失败快照时仍按封闭分类拒绝回退");
        Check(RustAudioSession.FormatSegmentedFailure(null, openRejected: true) == "分段音频不可用 [stage=Init reason=Open]",
            "分段原生打开失败应明确分类为 Init/Open");

        return passed;
    }
}
