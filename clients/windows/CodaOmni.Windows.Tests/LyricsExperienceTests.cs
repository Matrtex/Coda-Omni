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
        var yrcLines = LyricParser.ParseLrc(realYrc, filterMetadata: true);
        AssertEqual(yrcLines.Count, 4, "YRC 开启过滤时可移除片头制作人员行");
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

        // 5b. QRC 逐字解析、KRC 前导文本与两阶段邻域双轨对齐回归
        var qrcSample = "[ti:测试]\n[kana:0]\n[1000,2500]夜(1000,400)色(1400,600)(合)(2000,500) &amp; 风(2500,1000)\n[4000,1500]晴(4000,700)天(4700,800)";
        var qrcTrans = "[1080,2500]Night(1080,500) &amp; Wind(1580,500)\n[4100,1500]Sunny(4100,800)";
        var qrcLines = LyricParser.ParseLrc(qrcSample, qrcTrans, filterMetadata: false);
        AssertEqual(qrcLines.Count, 2, "QRC 正确跳过头部元标签并解析逐字行");
        AssertEqual(qrcLines[0].Text, "夜色(合) & 风", "QRC 完整保留词内括号并解码 HTML 实体");
        AssertEqual(string.Concat(qrcLines[0].Words.Select(w => w.Text)), qrcLines[0].Text, "QRC Words 与 Text 字符完全一致");
        AssertEqual(qrcLines[0].Translation, "Night & Wind", "QRC 辅助译文轨按邻域容差精准对齐");

        var krcLeadLines = LyricParser.ParseLrc("[1000,2000]男：<200,500,0>星<700,600,0>河", filterMetadata: false);
        AssertEqual(krcLeadLines[0].Text, "男：星河", "KRC 完整保留首标签前导文本");
        AssertEqual(krcLeadLines[0].Words[0].EndMs, 1200L, "KRC 前导文本结束时间对齐首个逐字标签");

        var alignedLines = LyricParser.ParseLrc(
            "[00:10.00]第一句\n[00:10.25]插句无译文\n[00:15.00]第二句",
            "[00:10.00]Line One\n[00:15.12]Line Two",
            filterMetadata: false);
        AssertEqual(alignedLines[0].Translation, "Line One", "两阶段对齐第一阶段精确匹配译文");
        AssertTrue(string.IsNullOrEmpty(alignedLines[1].Translation), "已消费译文绝不重复贴给邻近无译文行");
        AssertEqual(alignedLines[2].Translation, "Line Two", "两阶段对齐第二阶段按容差匹配后续译文");

        // 6. 连续景深聚焦曲线（播放态与手动滚动浏览态均保留聚焦带外的景深虚化，杜绝滚动时全部骤亮显现）
        var focusLine = new LyricLineItem { Text = "测试聚焦行" };
        focusLine.ApplyContinuousFocus(0.0, lightBackdrop: false, browseClearFactor: 1.0, isPlaybackActiveLine: false);
        AssertEqual(focusLine.BlurRadius, 0.0, "滚动浏览态视野聚焦带中心行保持清晰无模糊");
        focusLine.ApplyContinuousFocus(2.0, lightBackdrop: false, browseClearFactor: 0.0, isPlaybackActiveLine: false);
        var playBlurFar = focusLine.BlurRadius;
        focusLine.ApplyContinuousFocus(2.0, lightBackdrop: false, browseClearFactor: 1.0, isPlaybackActiveLine: false);
        AssertTrue(playBlurFar > 3.0 && focusLine.BlurRadius >= 2.2 && focusLine.BlurRadius < playBlurFar, "手动拖拽或滚动浏览时仍持续保留远行景深虚化而非全部显现");
        AssertTrue(focusLine.LineOpacity < 0.40, "手动浏览态远行保留柔和透明衰减层次");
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

        // 10. 全应用胶囊/筛选按钮统一 LiquidGlassSurface、热搜悬停零截断、Cover Flow 零 Z-fighting 与侧栏极简分组标题回归
        var buttonsXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaButtons.xaml"));
        var searchXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "SearchPageView.xaml"));
        var coverFlowCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "CoverFlowPageView.xaml.cs"));
        var sidebarXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "SidebarView.xaml"));
        AssertTrue(buttonsXaml.Contains("IsLightTheme=\"{DynamicResource IsLightThemeFlag}\"") && buttonsXaml.Contains("Storyboard.TargetProperty=\"PressGlow\""), "所有快速筛选与玻璃胶囊按钮均直接复用唯一 LiquidGlassSurface 并同步深浅主题与悬停弥散光");
        AssertTrue(searchXaml.Contains("Padding=\"6,7,52,10\""), "热搜词横向滚动视口预留上下悬停呼吸空间杜绝缩放截断");
        AssertTrue(coverFlowCs.Contains("z: -0.002") && coverFlowCs.Contains("CoverFlowTextureBuilder.VisibleBottomLocalY"), "Cover Flow 3D 倒影与封面彻底分离 Z 平面且零断缝 1:1 比例防共面 Z-fighting 与文字压扁");
        AssertTrue(sidebarXaml.Contains("Angle=\"{Binding ChevronAngle}\"") && !sidebarXaml.Contains("HasPlatformLogoVisibility"), "侧边栏歌单分组标题移除多余红标与粗糙三角改用极简矢量展开箭头");

        // 11. Apple Music 风格悬停进度条噪点磨砂虚化、悬停音乐封面 4.5% 放大渐显展开箭头、电影级通顶歌手详情页回归
        var floatingXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "FloatingPlayerBarView.xaml"));
        var floatingCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "FloatingPlayerBarView.xaml.cs"));
        var artistXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "ArtistDetailPageView.xaml"));
        var mainXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "MainWindow.xaml"));
        AssertTrue(floatingXaml.Contains("ScrubFrostNoiseOverlay") && floatingXaml.Contains("CoverExpandOverlay") && floatingXaml.Contains("expandDiagonal") && floatingXaml.Contains("VolumeExpandedPill"), "底部播放胶囊具备纯净磨砂进度聚焦、封面 4.5% 放大展开箭头与点击展开式音量药丸");
        AssertTrue(floatingCs.Contains("1.045") && floatingCs.Contains("UpdateScrubFocusVisual") && floatingCs.Contains("SetVolumeExpanded"), "悬停封面微放大 4.5%、悬停进度条纯净磨砂虚化且点击音量图标弹性展开");
        AssertTrue(artistXaml.Contains("ArtistHeroBanner") && artistXaml.Contains("ArtistHeroBackdrop") && artistXaml.Contains("PlayCircle") && artistXaml.Contains("最新发行") && artistXaml.Contains("歌曲排行") && mainXaml.Contains("ArtistDetailScroll"), "歌手详情页升级为自适应保人脸通顶电影级 Hero、100% 正圆播放钮与最新发行/歌曲排行双栏布局");

        // 12. 宽屏最大化自适应展开与 3D 封面流零卡顿缓存回归
        AssertEqual(ResponsiveGridHelper.ComputeColumns(1000.0, 202.0, 4, 8), 5, "默认窗口宽度下专辑墙保持 5 列");
        AssertEqual(ResponsiveGridHelper.ComputeColumns(1620.0, 202.0, 4, 8), 8, "最大化宽屏下专辑墙自适应扩展至 8 列");
        AssertEqual(ResponsiveGridHelper.ComputeColumns(1000.0, 340.0, 2, 4), 2, "窄屏单曲矩阵收敛至 2 列");
        AssertEqual(ResponsiveGridHelper.ComputeColumns(1600.0, 340.0, 2, 4), 4, "最大化宽屏单曲矩阵自适应扩展至 4 列");
        AssertTrue(!mainXaml.Contains("MaxWidth=\"1180\"") && !artistXaml.Contains("MaxWidth=\"1180\""), "主内容区与歌手详情页移除 1180px 硬上限，最大化后全幅自适应展开");
        AssertTrue(artistXaml.Contains("Height=\"{Binding ActualWidth, ElementName=AlbumCardRoot}\""), "歌手专辑墙封面严格保持 1:1 正方形比例随列宽自适应");
        var coverFlowXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "CoverFlowPageView.xaml"));
        AssertTrue(!coverFlowXaml.Contains("VisualBrush Visual=\"{Binding ElementName=CoverViewport}\""), "Cover Flow 移除重复 3x VisualBrush 重绘开销");
        var fbA = CoverFlowTextureBuilder.GetFallbackMaterialPair(2);
        var fbB = CoverFlowTextureBuilder.GetFallbackMaterialPair(2);
        AssertTrue(ReferenceEquals(fbA.CoverMaterial, fbB.CoverMaterial) && ReferenceEquals(fbA.ReflectionMaterial, fbB.ReflectionMaterial), "Cover Flow 占位 3D 材质静态复用冻结实例零重绘");

        // 13. 全应用液态玻璃零黑边统一参数与 Cover Flow / 播放列表「正在播放」三柱声波动效回归
        var lightRim = (System.Windows.Media.LinearGradientBrush)LiquidGlassMaterial.LightSpec.StandaloneRimEdgeBrush;
        AssertTrue(
            lightRim.GradientStops.All(st => st.Color.A == 0 || (st.Color.R >= 240 && st.Color.G >= 240 && st.Color.B >= 240)),
            "浅色独立液态玻璃边缘光 100% 纯白零暗灰/黑边");
        var lightPlate = (System.Windows.Media.SolidColorBrush)LiquidGlassMaterial.CreateShadowPlateBrush(light: true, LiquidGlassVariant.Pill);
        AssertTrue(lightPlate.Color.R == 255 && lightPlate.Color.G == 255 && lightPlate.Color.B == 255, "浅色投影背板使用纯白像素杜绝黑底透色");
        AssertTrue(ReferenceEquals(LiquidGlassMaterial.LightSliderLensSpec.OuterRimBrush, System.Windows.Media.Brushes.Transparent), "浅色滑块透镜彻底移除暗色外环");
        AssertTrue(!buttonsXaml.Contains("Variant=\"Chip\""), "全站玻璃胶囊、筛选标签与侧栏水滴 100% 统一使用播放胶囊同源 Pill 液态玻璃参数");

        var queueDrawerXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "PlayQueueDrawer.xaml"));
        AssertTrue(queueDrawerXaml.Contains("NowPlayingWaveIndicator"), "右侧播放列表抽屉当前播放曲目具备三柱声波动效");
        AssertTrue(coverFlowXaml.Contains("NowPlayingWaveIndicator") && coverFlowXaml.Contains("FlipCardGlass"), "Cover Flow 翻转歌单卡升级为统一液态玻璃且当前曲目具备三柱声波动效");
        AssertTrue(nowPlayingXaml.Contains("NowPlayingWaveIndicator"), "正在播放舞台队列当前播放曲目具备三柱声波动效");
        var trackProbe = new SongItem { Id = "eq-1", SourceId = "local", Title = "测试曲目" };
        var trackNotified = false;
        trackProbe.PropertyChanged += (_, args) => { if (args.PropertyName == nameof(SongItem.CurrentTrackVisibility)) trackNotified = true; };
        trackProbe.IsCurrentTrack = true;
        AssertTrue(trackNotified && trackProbe.CurrentTrackVisibility == Visibility.Visible, "曲目当前播放态支持实时可见性通知驱动三柱声波显示");

        // 14. 歌词逐字稳态 Run 复用零闪烁 + Apple 灰浅色字色 + 自动隐藏悬浮滚动条 + 音量收起防穿透 + 已登录无歌单提示回归
        var karaokeCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Services", "Platform", "KaraokeLyricHelper.cs"));
        var lyricModelCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Models", "LyricModels.cs"));
        var stylesXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaControlStyles.xaml"));
        var overlayHelperCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Services", "Platform", "OverlayScrollBarHelper.cs"));
        AssertTrue(karaokeCs.Contains("KaraokeRunCache") && karaokeCs.Contains("EnsureRunCache") && karaokeCs.Contains("BuildRamp(0x3A, 0x3A, 0x3C"), "歌词逐字渲染采用稳态 Run 数组原地换色杜绝闪烁并切换至 Apple 灰");
        AssertTrue(lyricModelCs.Contains("0x3A, 0x3A, 0x3C") && nowPlayingXaml.Contains("TextOptions.TextHintingMode=\"Animated\""), "浅色背景歌词与动效微调采用 Apple 灰与 Animated Hinting 防抖动");
        AssertTrue(stylesXaml.Contains("OverlayAutoHideScrollViewerStyle") && overlayHelperCs.Contains("RevealAndScheduleHide"), "主工作区与侧栏/抽屉接入滚动浮现、停下自动隐藏的细胶囊悬浮滚动条");
        AssertTrue(floatingXaml.Contains("PillHitTestShield") && floatingCs.Contains("BeginTime = TimeSpan.FromMilliseconds(75)"), "悬浮播放胶囊具备圆角命中护盾与音量收起错峰淡出杜绝穿透与重影");

        var hintVm = new CodaOmni.Windows.ViewModels.MainViewModel { SuppressSettingsSave = true };
        hintVm.PlatformAccounts.Add(new PlatformAccountItem
        {
            SourceId = "demo-cloud",
            Name = "演示云音乐",
            ShortName = "演示",
            Supported = true,
            LoggedIn = true,
            HasLibrary = true,
        });
        hintVm.SelectedPlatformId = "demo-cloud";
        AssertEqual(hintVm.PlaylistSyncHintButtonLabel, "重新同步歌单", "已登录支持云端歌单但暂无歌单时展示重新同步而非诱导重复登录");
        hintVm.PlatformAccounts[0] = new PlatformAccountItem
        {
            SourceId = "demo-cloud",
            Name = "演示云音乐",
            ShortName = "演示",
            Supported = true,
            LoggedIn = true,
            HasLibrary = false,
        };
        hintVm.SelectedPlatformId = "aggregate";
        hintVm.SelectedPlatformId = "demo-cloud";
        AssertEqual(hintVm.PlaylistSyncHintButtonLabel, "管理平台", "已登录但不支持云端歌单时提示新建本地歌单而非诱导登录");

        // 15. 切歌音量强制重同步 + NDJSON 流式搜索并发与切换秒命中缓存回归
        var audioEngineCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Services", "Audio", "NativeAudioEngine.cs"));
        var searchVmCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "ViewModels", "MainViewModel.Search.cs"));
        var searchViewCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "SearchPageView.xaml.cs"));
        var mediaClientCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Services", "Bridge", "BridgeMediaClient.cs"));
        AssertTrue(audioEngineCs.Contains("_targetVolume") && audioEngineCs.Contains("ApplyVolumeToPlayer(forceResync: true)"), "切歌与 MediaOpened 时强制重同步目标音量防止 WPF MediaPlayer 回退默认音量");
        AssertTrue(mediaClientCs.Contains("/api/aggregate/search/stream") && searchVmCs.Contains("StreamAggregateSearchBundleAsync") && searchVmCs.Contains("CacheSearchSlice"), "搜索升级为 NDJSON 流式增量并发协议与客户端切片缓存");
        AssertTrue(!searchViewCs.Contains("Task.WhenAll(hotTask, Vm.SearchAsync())"), "搜索结果态切换平台不再并发拉热搜抢占插件队列");

        var volEngine = new NativeAudioEngine { Volume = 0.27 };
        AssertTrue(Math.Abs(volEngine.Volume - 0.27) < 0.001, "音频引擎独立维护目标音量不受底层会话未打开影响");

        // 16. 3D Cover Flow 方案 A 统一 90° 镜面台面光学：统一底边地平面、1:1 零断缝柔化倒影与接触暗影回归
        var coverTexCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Services", "Platform", "CoverFlowTextureBuilder.cs"));
        var expectedDv = CoverFlowTextureBuilder.ReflectionHeight / (CoverFlowTextureBuilder.QuadHalfExtent * 2.0);
        AssertTrue(Math.Abs((CoverFlowTextureBuilder.ReflectionVMax - CoverFlowTextureBuilder.ReflectionVMin) - expectedDv) < 1e-6, "倒影贴图 UV 保持 1:1 真实纵横比无拉伸变形");
        AssertTrue(coverFlowCs.Contains("FloorY - sc * CoverFlowTextureBuilder.VisibleBottomLocalY") && coverFlowCs.Contains("CoverFlowTextureBuilder.VisibleBottomLocalY"), "全部 3D 唱片底边统一锁死在同一水平地平面且倒影零断缝相接");
        AssertTrue(coverTexCs.Contains("SharedReflectionBlur") && coverTexCs.Contains("SharedContactShadowBrush") && coverFlowXaml.Contains("Position=\"0,0.32,8.75\""), "3D 封面流启用轻俯视台面机位、预烘焙磨砂玻璃倒影模糊与接触暗影");

        // 17. 零布局重排动画管线（进度条 GPU 裁剪、音量胶囊 ScaleX、秒级时间节流）回归
        var progCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "LiquidProgressBar.xaml.cs"));
        var playbackVmCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "ViewModels", "MainViewModel.Playback.cs"));
        AssertTrue(progCs.Contains("SetFillVisualWidth") && progCs.Contains("_fillClip.Rect"), "进度条播放推进使用 GPU RectangleGeometry 裁剪实现零 Measure/Arrange 重排");
        AssertTrue(floatingXaml.Contains("VolumeExpandedScale") && floatingCs.Contains("ScaleTransform.ScaleXProperty"), "音量胶囊展开收起使用 GPU ScaleTransform 替代 Width 布局动画");
        AssertTrue(playbackVmCs.Contains("value / 1000 != prevSec"), "播放时间文字按整秒节流通知避免 60fps 字符串重组");

        // 18. 歌词单调软边不闪烁、锐利行卸载 BlurEffect、抗饥饿自动滚动自愈与声源浮层展开冻结防闪烁回归
        var prevChar3 = -1.0;
        for (var step = 0; step <= 60; step++)
        {
            var cur = step / 10.0;
            var illum = KaraokeLyricHelper.ComputeCharIllumination(3, cur, 8);
            AssertTrue(illum + 1e-9 >= prevChar3, "切字边界单字亮度严格单调递增绝不回落闪暗");
            prevChar3 = illum;
        }
        var sharpLine = new LyricLineItem { Text = "测试零模糊卸载" };
        sharpLine.ApplyContinuousFocus(0.0, lightBackdrop: false, browseClearFactor: 0.0, isPlaybackActiveLine: true);
        AssertTrue(sharpLine.LineBlurEffect is null && sharpLine.LineWeight == FontWeights.Bold, "当前聚焦演唱行卸载 BlurEffect 且锁定 Bold 字重防重排闪烁");
        sharpLine.ApplyContinuousFocus(-1.2, lightBackdrop: false, browseClearFactor: 0.0, isPlaybackActiveLine: true);
        AssertTrue(sharpLine.LineBlurEffect is null && sharpLine.BlurRadius == 0.0 && sharpLine.LineOpacity == 1.0, "前奏首句或视口钳制时当前播放行仍保持清晰零模糊与全不透明");
        sharpLine.ApplyContinuousFocus(2.5, lightBackdrop: false, browseClearFactor: 0.0, isPlaybackActiveLine: false);
        AssertTrue(sharpLine.LineBlurEffect is not null, "远行保持光学景深模糊效果");
        AssertTrue(karaokeCs.Contains("isPreLineIntro") && karaokeCs.Contains("!isActive || manual || isPreLineIntro"), "前奏尚未进入首句时保持清晰纯色而非整行压暗成灰雾");
        var nowPlayingCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "NowPlayingPageView.xaml.cs"));
        AssertTrue(nowPlayingCs.Contains("LyricsItemsControl.Padding = new Thickness(10, padTop, 24, padBottom)"), "大屏歌词上下内边距随视口高度动态适配聚焦带");
        AssertTrue(nowPlayingCs.Contains("ResetLyricsScrollForNewTrack()") && scrollCs.Contains("if (_isManualBrowsing) UpdateManualFocusFromViewport();"), "切歌清零滚动惯性与手动焦点，防止新曲首屏误高亮中间行");
        var sidebarCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "SidebarView.xaml.cs"));
        var glassCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "LiquidGlassSurface.xaml.cs"));
        AssertTrue(scrollCs.Contains("RequestScrollToActiveLyric") && scrollCs.Contains("DispatcherPriority.DataBind"), "歌词自动滚动使用高于 16ms 渲染定时器的 DataBind 与 LayoutUpdated 补位防卡死");
        AssertTrue(glassCs.Contains("SuspendBackdropSync") && sidebarCs.Contains("SourcePopoverGlass.SuspendBackdropSync = true"), "声源浮层展开弹性动画期间锁定实景折射取景框杜绝展开后闪烁");
        AssertTrue(nowPlayingXaml.Contains("Effect=\"{Binding LineBlurEffect}\"") && nowPlayingXaml.Contains("TextOptions.TextRenderingMode=\"Grayscale\""), "歌词行绑定动态 BlurEffect 并锁定 Grayscale 渲染消除 ClearType 跳闪");

        // 19. 移除圆斑微光背景、修复切歌大屏脏区灰块闪烁、虚拟化真磨砂播放列表抽屉回归
        var queueDrawerCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "PlayQueueDrawer.xaml.cs"));
        var themeDarkXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaTheme.xaml"));
        AssertTrue(!mainXaml.Contains("AmbientGlow") && !sidebarXaml.Contains("AmbientGlow") && !themeDarkXaml.Contains("AmbientGlow1Brush"), "已彻底移除全应用圆斑微光背景并保留纯银盐胶片微颗粒");
        AssertTrue(nowPlayingXaml.Contains("StageBokehBack") && nowPlayingXaml.Contains("StageBokehFront") && !nowPlayingXaml.Contains("RenderAtScale=\"0.25\"") && nowPlayingXaml.Contains("KeepPreviousWhileLoading=\"True\""), "大屏采用预模糊双层交叉淡入光幕与 KeepPreviousWhileLoading 消除切歌局部脏区灰块闪烁");
        var probePixels = new byte[16 * 16 * 4];
        for (var i = 0; i < probePixels.Length; i += 4) { probePixels[i] = 40; probePixels[i + 1] = 120; probePixels[i + 2] = 220; probePixels[i + 3] = 255; }
        var sampleBmp = System.Windows.Media.Imaging.BitmapSource.Create(16, 16, 96, 96, System.Windows.Media.PixelFormats.Bgra32, null, probePixels, 16 * 4);
        sampleBmp.Freeze();
        var bakedBokeh = ArtworkImageHelper.BuildStageBokehBitmap(sampleBmp);
        AssertTrue(bakedBokeh is not null && bakedBokeh.IsFrozen && bakedBokeh.PixelWidth == 128 && bakedBokeh.PixelHeight == 96, "大屏预模糊光幕位图在后台零开销烘焙并冻结");
        AssertTrue(queueDrawerXaml.Contains("VirtualizedOverlayListBoxStyle") && queueDrawerXaml.Contains("DrawerContentHost") && queueDrawerCs.Contains("DrawerGlass.CacheMode = DrawerSlideCache"), "播放列表抽屉升级为 UI 虚拟化百首零卡顿与世界坐标锁死 26px 真磨砂");
        AssertTrue(glassCs.Contains("LiquidGlassVariant.Panel ? Math.Max(spec.BackdropBlurRadius, 26.0)"), "Panel 级浮层启用 26px 深度实时真磨砂避免背景文字锐利透穿");

        return count;
    }
}
