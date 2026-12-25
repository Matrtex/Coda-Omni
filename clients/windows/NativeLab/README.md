# Coda-Omni Windows 原生实验客户端

这个独立程序用于判断能否在不随包分发 .NET 桌面运行时的前提下保留 Windows 体验。基线是 v0.1.15（b2f4595），审计另对照了 29891a7 的交互变更。尚未获准替换 WPF，不接管文件关联、升级、注册表、正式曲库或插件配置。

## 快速体验

打开 `CodaNativeLab.exe`。无文件时使用原创风景纹理和静默演示时间轴。点击底栏或按回车进入播放页，按空格推动或暂停演示。拖入自己有权使用的本地音乐或目录可切换到实际曲库，首次导入不会播放。程序不会保存导入记录。

| 操作 | 行为 |
| --- | --- |
| 回车 / Esc | 展开或收起舞台 / 退出舞台 |
| 点击顶端抓手 / 下拉 | 收起 / 达到 96 DIP 时收起，否则回弹 |
| 空格 / 左右方向键 | 播放暂停 / 上一首和下一首 |
| 拖动进度条 / 音量条 | 松手提交一次进度 / 调节当前应用音量 |
| 歌词滚轮、拖动、点击 | 浏览、惯性滑动、定位。播放中结束浏览 2.6 秒后恢复跟随 |
| 点击右上角按钮或按 T | 在浏览页切换主题，切换中可反向 |
| 封面墙 / Home | 拖动画面或滚轮浏览，按 Home 回主页 |

只处理本地路径，按扩展名选择 MP3、FLAC、M4A、WAV、AAC 与 OGG。实际可播范围取决于编解码器。歌词读取同名 UTF-8 LRC。内嵌 JPEG、PNG 由 WIC 在后台按需裁切，最长边 512 像素。遇到超限、损坏或无封面的文件使用占位图。曲库分批使用内存 SQLite，应用退出后不保留。

## 复现

在 Windows x64 安装 MSVC Rust 工具链、Visual Studio C++ 构建工具、包含 FXC 的 Windows SDK。在本目录使用 PowerShell。若编译器不在常规 SDK 目录，可用环境变量 `FXC` 指定路径。

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS='-C target-feature=+crt-static'
cargo fmt --check
cargo clippy --target x86_64-pc-windows-msvc --locked --all-targets -- -D warnings
cargo test --target x86_64-pc-windows-msvc --locked -- --include-ignored
cargo build --release --target x86_64-pc-windows-msvc --locked
$exe=Resolve-Path 'target/x86_64-pc-windows-msvc/release/CodaNativeLab.exe'
$dir=Join-Path $env:TEMP ([guid]::NewGuid().ToString('N'))
Start-Process -FilePath $exe -ArgumentList "--probe `"$dir`"" -WindowStyle Hidden -Wait
Get-Content (Join-Path $dir 'probe.json')
python ../../../tools/measure_native_lab.py $exe
```

测试中的隐藏窗口和静音 PCM 设备用例要求有可用桌面和音频输出设备。另设 `$env:CODA_LAB_WARP='1'` 后复跑窗口与合成测试可强制软件渲染。测量脚本可附加 `--bridge <Rust桥接程序> --stub <无载荷向导>`，只估算组合体积，不能据此认定已完成 Full 安装。

`--probe` 只接受新目录，使用静默示例保存真实交换链画面。180 帧统计在预热后按固定时间步推进，计时范围为模型更新至 Present 返回，不测显示器实际呈现。详见同目录 AUDIT.md。
