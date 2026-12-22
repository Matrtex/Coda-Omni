// Windows 桌面歌词位置缓存/紧凑布局、高精度多格式逐字同步解析与物理惯性拖拽滚动专项回归测试。

using System.IO;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.Views;

namespace CodaOmni.Windows.Tests;

internal static class LyricsExperienceTests
{
    public static int RunAll(string? repoRoot)
    {
        if (string.IsNullOrWhiteSpace(repoRoot))
        {
            throw new InvalidOperationException("[FAIL] 未定位到仓库根目录");
        }
        var count = 0;

        void AssertEqual<T>(T actual, T expected, string label)
        {
            if (!EqualityComparer<T>.Default.Equals(actual, expected))
            {
                throw new InvalidOperationException($"[FAIL] {label}: expected={expected}, actual={actual}");
            }
            count++;
        }

        void AssertTrue(bool cond, string label)
        {
            if (!cond) throw new InvalidOperationException($"[FAIL] {label}");
            count++;
        }

        // 1. 桌面歌词位置缓存持久化与非法浮点值清洗
        var tmpDir = Path.Combine(Path.GetTempPath(), $"coda-lyrics-pos-test-{Guid.NewGuid():N}");
        try
        {
            var svc = new LocalLibraryService(tmpDir);
            var def = svc.LoadSettings();
            AssertTrue(!def.DesktopLyricsCenterX.HasValue && !def.DesktopLyricsTop.HasValue, "首次启动桌面歌词默认无覆盖坐标");

            svc.SaveSettings(new WindowsAppSettings
            {
                DesktopLyricsCenterX = 1120.5,
                DesktopLyricsTop = 760.0
            });
            var reloaded = svc.LoadSettings();
            AssertEqual(reloaded.DesktopLyricsCenterX, 1120.5, "桌面歌词水平中心位置持久化保留");
            AssertEqual(reloaded.DesktopLyricsTop, 760.0, "桌面歌词纵向顶边位置持久化保留");
        }
        finally
        {
            try { Directory.Delete(tmpDir, true); } catch { }
        }

        // 2. 桌面歌词紧凑自适应尺寸与多屏安全钳制（杜绝短歌词拖着 860px 巨宽空框）
        var (shortW, shortH) = DesktopLyricsWindow.ComputeCompactSize(280, 0, hasTranslation: false, maxWorkAreaWidth: 1920);
        AssertTrue(shortW >= 320 && shortW <= 360, "短句桌面歌词窗口紧凑贴合文字宽度而非固定 860px");
        AssertEqual(shortH, 98.0, "无译文时桌面歌词窗口自动收缩至紧凑单行高度");

        var (dualW, dualH) = DesktopLyricsWindow.ComputeCompactSize(420, 480, hasTranslation: true, maxWorkAreaWidth: 1920);
        AssertTrue(dualW >= 520 && dualW <= 560, "带长译文时桌面歌词按两者最大宽度贴合扩展");
        AssertEqual(dualH, 124.0, "存在译文时桌面歌词平滑扩展为双行高度");

        var (minW, _) = DesktopLyricsWindow.ComputeCompactSize(40, 0, hasTranslation: false, maxWorkAreaWidth: 1920);
        AssertEqual(minW, 232.0, "极短歌词保持不截断悬停控制胶囊的最小安全宽度");

        var (clampedLeft, clampedTop) = DesktopLyricsWindow.ClampPositionToVirtualScreen(
            centerX: 2500,
            top: 1500,
            width: 360,
            height: 98,
            virtualBounds: new Rect(0, 0, 1920, 1080));
        AssertTrue(clampedLeft + 360 <= 1920 && clampedTop + 98 <= 1080, "切换分辨率或断开副屏时桌面歌词自动钳制在可视桌面内");

        // 3. 真实 YRC 逐字歌词解析（含首尾空白修剪对齐、词内括号保留与精确毫秒进度）
        var realYrc = "[0,1000](0,1000,0) 作词 : 测试\n"
            + "[79350,3290](79350,230,0)就(79580,200,0)算(79780,590,0)世(80370,680,0)界 (81050,200,0)挡(81250,220,0)在(81470,220,0)我(81690,290,0)前(81980,660,0)面\n"
            + "[82670,7210](82670,240,0)猖(82910,240,0)狂(83150,490,0)地(83640,1510,0)说 (85150,350,0)别(85500,690,0)再(86190,900,0)奢(87090,650,0)侈(87740,690,0)浪(88430,1450,0)费\n"
            + "[91500,2000](91500,500,0)合(92000,500,0)(唱)(92500,500,0)吧\n"
            + "[95000,1500](95000,1500,0)收尾";
        var yrcLines = LyricParser.ParseLrc(realYrc);
        AssertEqual(yrcLines.Count, 4, "YRC 自动过滤片头制作人员行");
        var targetLine = yrcLines[1];
        AssertEqual(targetLine.Text, "猖狂地说 别再奢侈浪费", "YRC 拼接文本保留句中空格");
        AssertEqual(string.Concat(targetLine.Words.Select(w => w.Text)), targetLine.Text, "YRC Words 与 Text 字符长度完全一致无游标偏移");
        AssertEqual(yrcLines[2].Text, "合(唱)吧", "YRC 正向前瞻完整保留词内括号不截断");

        // 88,000ms (1:28) 时已唱完「猖狂地说 别再奢侈」（9字符）并进入「浪」(87740..88430)，精准处于第 9~10 字之间
        var cursorAt128 = KaraokeLyricHelper.ComputeSungCharPosition(targetLine, 0.0, 88_000, 0);
        AssertTrue(cursorAt128 > 9.2 && cursorAt128 < 9.7, "YRC 逐字游标在 1:28 精准落于「浪」字而非落后半句");
        var progAt128 = KaraokeLyricHelper.ComputeEffectiveLineProgress(targetLine, 88_000, 0, nextLineStartMs: 91_500);
        AssertTrue(progAt128 > 0.83 && progAt128 < 0.90, "桌面与全屏统一逐字进度与人声实时同步");

        // 4. TTML XML DOM 抗嵌套（跳过嵌套 x-bg 和声并保留 span 间英文空格）
        var nestedTtml = "<tt><body><div><p begin=\"00:01.000\" end=\"00:04.000\">"
            + "<span begin=\"00:01.000\" end=\"00:02.000\">Hello</span> "
            + "<span begin=\"00:02.000\" end=\"00:03.500\">World</span>"
            + "<span ttm:role=\"x-bg\"><span begin=\"00:03.500\" end=\"00:04.000\">(echo)</span></span>"
            + "</p></div></body></tt>";
        var ttmlLines = LyricParser.ParseTtml(nestedTtml);
        AssertEqual(ttmlLines.Count, 1, "XML DOM 正确解析嵌套 TTML");
        AssertEqual(ttmlLines[0].Text, "Hello World", "TTML 保留词间空格且彻底跳过嵌套 x-bg 和声");
        AssertEqual(string.Concat(ttmlLines[0].Words.Select(w => w.Text)), "Hello World", "TTML Words 与 Text 完全一致");

        // 5. 纯 LRC 空时间戳截断与长间奏智能演唱时长限幅
        var lrcWithPause = "[01:23.14]猖狂地说 别再奢侈浪费\n[01:29.00]\n[01:36.25]我多想找到你";
        var lrcLines = LyricParser.ParseLrc(lrcWithPause, filterMetadata: false);
        AssertEqual(lrcLines.Count, 2, "空时间行不生成空白歌词条目");
        AssertEqual(lrcLines[0].EndMs, 89_000L, "空时间戳屏障准确截断上一句结束时间");

        var lrcLongGap = new LyricLineItem { StartMs = 83_140, EndMs = 98_140, Text = "猖狂地说 别再奢侈浪费" };
        var smartProg = KaraokeLyricHelper.ComputeEffectiveLineProgress(lrcLongGap, 87_000, 0, nextLineStartMs: 98_140);
        AssertTrue(smartProg >= 0.95, "无逐字纯 LRC 遇到长间奏时自动按有效演唱时长限幅不再拖慢滞后");

        // 6. 连续景深聚焦曲线（播放态柔焦层次 + 手动浏览态清晰解除强模糊）
        var focusLine = new LyricLineItem { Text = "测试聚焦行" };
        focusLine.ApplyContinuousFocus(2.0, lightBackdrop: false, browseClearFactor: 0.0, isPlaybackActiveLine: false);
        var playBlurFar = focusLine.BlurRadius;
        var playOpacityFar = focusLine.LineOpacity;
        focusLine.ApplyContinuousFocus(2.0, lightBackdrop: false, browseClearFactor: 1.0, isPlaybackActiveLine: false);
        AssertTrue(playBlurFar > 3.0 && focusLine.BlurRadius < 0.4, "手动拖拽或滚动浏览时平滑解除远景重度模糊保持清晰可读");
        AssertTrue(focusLine.LineOpacity > playOpacityFar + 0.2, "手动浏览态抬高邻行可读透明度");
        AssertEqual(focusLine.LineFontSize, 26.5, "歌词基础字号保持稳态改用 GPU ScaleTransform 消除回流跳动");

        // 7. 源码契约回归：全屏物理惯性滚动、左键长按拖拽与聚焦时间引导线
        var nowPlayingXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "NowPlayingPageView.xaml"));
        var scrollCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "NowPlayingPageView.LyricsScroll.cs"));
        var desktopCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Dialogs", "DesktopLyricsWindow.xaml.cs"));
        AssertTrue(nowPlayingXaml.Contains("PreviewMouseLeftButtonDown=\"OnLyricsDragMouseDown\"") && !nowPlayingXaml.Contains("LyricsFocusGuideOverlay"), "全屏歌词支持左键拖拽手势且已移除遮挡歌词的丑陋横线");
        AssertTrue(scrollCs.Contains("LyricsScrollMode.Inertia") && scrollCs.Contains("ApplyContinuousLyricsFocus"), "全屏歌词已升级为临界阻尼弹簧、惯性滑行与连续景深聚焦");
        AssertTrue(desktopCs.Contains("SaveDesktopLyricsPosition") && desktopCs.Contains("UpdateCompactWindowBounds"), "桌面歌词已接入位置持久化与紧贴歌词自适应尺寸");

        // 8. 音量与液态玻璃滑块边缘严丝合缝对齐、通透光学透镜与三态静音联动回归
        var (zeroLeft, zeroFill) = CodaOmni.Windows.Views.Shell.LiquidProgressBar.ComputeThumbGeometry(74.0, 0.0, 11.0, thumbVisible: true);
        AssertEqual(zeroLeft, 0.0, "0% 音量滑珠左缘齐平轨道起点");
        AssertEqual(zeroFill, 0.0, "0% 音量填充轨完全归零");

        var (maxRestLeft, maxRestFill) = CodaOmni.Windows.Views.Shell.LiquidProgressBar.ComputeThumbGeometry(74.0, 1.0, 11.0, thumbVisible: true);
        AssertEqual(maxRestLeft + 11.0, 74.0, "100% 最大音量静息圆珠右缘严丝合缝齐平轨道终点不缩进");
        AssertEqual(maxRestFill, 74.0, "100% 最大音量填充轨满宽无露尾错位");

        var (maxDragLeft, maxDragFill) = CodaOmni.Windows.Views.Shell.LiquidProgressBar.ComputeThumbGeometry(74.0, 1.0, 22.0, thumbVisible: true);
        AssertEqual(maxDragLeft + 22.0, 74.0, "100% 最大音量拖拽态液态玻璃胶囊右缘严丝合缝齐平终点");
        AssertEqual(maxDragFill, 74.0, "100% 拖拽态填充轨完全对齐");

        var (midLeft, midFill) = CodaOmni.Windows.Views.Shell.LiquidProgressBar.ComputeThumbGeometry(74.0, 0.5, 22.0, thumbVisible: true);
        AssertEqual(midLeft + 11.0, 37.0, "50% 音量滑珠中心精准对齐轨道中点");
        AssertEqual(midFill, 37.0, "50% 填充轨终止于晶透玻璃胶囊正中透出折射分界");

        var lightLensGrad = (System.Windows.Media.LinearGradientBrush)LiquidGlassMaterial.LightSliderLensSpec.BodyBrush;
        AssertTrue(lightLensGrad.GradientStops[1].Color.A < 0x80, "浅色液态玻璃滑珠中段高通透折射（非实心灰泥）");
        var darkLensGrad = (System.Windows.Media.LinearGradientBrush)LiquidGlassMaterial.DarkSliderLensSpec.BodyBrush;
        AssertTrue(darkLensGrad.GradientStops[1].Color.A < 0x60, "深色液态玻璃滑珠中段高通透折射");

        var volVm = new CodaOmni.Windows.ViewModels.MainViewModel { SuppressSettingsSave = true };
        volVm.Volume = 0.8;
        AssertEqual(volVm.VolumeIconKey, "volumeHigh", "高音量自动展示双波扬声器图标");
        AssertEqual(volVm.VolumePercentLabel, "80%", "音量百分比文案准确");
        volVm.ToggleMute();
        AssertEqual(volVm.IsMuted, true, "一键静音成功归零");
        AssertEqual(volVm.VolumeIconKey, "volumeMute", "静音态自动切换静音斜杠图标");
        AssertEqual(volVm.VolumePercentLabel, "静音", "静音文案准确");
        volVm.ToggleMute();
        AssertTrue(Math.Abs(volVm.Volume - 0.8) < 0.01, "再次点击静音键精准恢复静音前音量");
        volVm.Volume = 0.35;
        AssertEqual(volVm.VolumeIconKey, "volumeLow", "中低音量自动切换单波低音量图标");

        // 9. 第三方社区扩展确认采用统一液态玻璃弹窗，彻底消除系统原生 MessageBox
        var catalogCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "ViewModels", "MainViewModel.Catalog.cs"));
        var disclaimerXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Dialogs", "CommunityDisclaimerDialog.xaml"));
        AssertTrue(!catalogCs.Contains("MessageBox.Show") && catalogCs.Contains("new CommunityDisclaimerDialog()"), "社区扩展确认使用统一液态玻璃弹窗而非系统原生 MessageBox");
        AssertTrue(disclaimerXaml.Contains("IosSquircleBorder") && disclaimerXaml.Contains("PrimaryPillButtonStyle"), "社区扩展确认弹窗复用统一连续曲率圆角与胶囊按钮样式");

        return count;
    }
}
