# 分段播放时间轴回归

`timeline.csv` 是 UTF-8、逗号分隔、无引号的测试数据，首行是字段名，`-` 表示该项不适用。每行独立。所有音频均为本地合成的单声道静音，片序从 0 开始。每声道一个采样点组成一帧。

| 输入列 | 约定 |
| --- | --- |
| id, rate_hz, parts | 用例名、源采样率、总片数 |
| frames, tail_frames | 普通片和末片各自的真实帧数。测试载体每包 4096 帧 |
| estimate_ms, known | 未取片的初始毫秒估时。first 表示首片已测，all 表示全部已测 |
| seek_ms | 在 READY 暂停时发起的原始定位目标，空缺表示连续播放 |
| fault | None 正常。Missing、Timeout、Clock 模拟末片被拒、超时、时钟校验失败。Manifest 模拟刷新丢失复测标记。ShortRead 少一个响应字节。FewerFrames、ExtraPacket 分别少解或多解一包。Init 和 Output 模拟初始化段为空和输出探测失败 |

| 预期列 | 约定 |
| --- | --- |
| initial_ms | 初始清单的总时长，即使输出尚未建立也可单独计算 |
| part, skip_frames | 目标片取回并刷新后的片序和片内丢弃帧数，连续播放均为 0 |
| duration_ms, position_ms, state | Windows 原生终态快照，失败也保留归零前进度。显示总长至少覆盖已播放进度 |
| stage, reason, delta_frames | 故障阶段、枚举原因和已解码减去应解码的帧数。无可比帧数时为空缺 |

实测片按帧数除以源采样率写入清单，秒保留九位小数。先累计时间，再按源采样率四舍五入到整帧。显示毫秒向下取整。每次定位先刷新，打开候选片后再次刷新，若边界已跨过原目标则重新选片。末片完整读取后刷新并只验证实际读取的后缀，含定位时丢弃的样本。故障优先于正常读尽。整曲和无复测时钟的音源保留原提前结束保护。

`cold_far` 只取第 0、4 片，跳过的三片分别低估 4 ms，末尾快照仍差 12 ms。`known_far` 已知全部边界。`reselect` 取回第 1 片后应改选第 2 片。`long_over` 和 `long_under` 的累计估差分别为 +1540 ms 和 −1600 ms。

## 独立运行

在仓库根目录运行以下命令。第一条只需 Rust 标准库。第二条使用本机随机回环端口、生产分片解码器、内存输出和生产渲染回调，无需真实设备、插件或外部资源。

```sh
cargo test --locked --offline --manifest-path core/native/Cargo.toml --no-default-features timeline_tests
cargo test --locked --offline --manifest-path core/native/Cargo.toml recovery_tests::streams -- --nocapture --test-threads=1
```

`silent.mp4` 为 FFmpeg 9.1 产生的单片种子。测试在内存中按固定盒布局改写采样率、片序、时间戳和包数，其他版本的封装器可能更改布局。重新生成时另存为新文件并先核对偏移。

```sh
ffmpeg -f lavfi -i anullsrc=r=48000:cl=mono -af atrim=end_sample=65536 -c:a alac -movflags empty_moov+frag_keyframe+default_base_moof+skip_trailer -f mp4 new-silent.mp4
```
