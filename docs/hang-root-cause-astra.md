# Windows 播放舞台失焦后出现“未响应”的现场分析

2026-12-26 · Windows 10 x64 build 19045 · Coda-Omni 0.1.17

## 结论与处理建议

**本次弹窗最可信的原因是等待下一帧时屏蔽了鼠标移动，导致 Windows 在长时间没有新消息时把仍在工作的窗口判成挂起。** 用户看到的系统对话框是真实的。现场窗口还能迅速回答消息，前两次采样与第三次采样的 UI 线程调用栈也有变化。用同一段等待函数，移除音乐、网络、显卡和托盘后仍能触发系统判挂。只恢复一位输入标志，判挂从 61/80 降到连续三轮 0/240。

建议先发布小范围验证版，保留系统挂起检测和现有看门狗。本次修改只调整帧等待的唤醒条件，不改播放、网络或系统设置。它解决了可重复的判挂条件。**两次最小化时的长心跳间隔还需要独立验证**，也没有证据证明所有旧版本的挂起均有相同原因。

## 现场时间线

以下均为本地时间 UTC+8，原日志用 UTC。工作树起点为 `ffeea59`，已比对任务指定的 `ab20089`。两者 NativeLab 仅设置页测试版本号不同，Rust 桥接的差异为版本信息，安装器路径变更不涉及运行中的消息循环。未找到 `docs/bug-queue.md`，已核对 `docs/WINDOWS_MIGRATION.md`、`clients/windows/NativeLab/AUDIT.md`、提交历史与本机日志。

| 时间 | 直接观测 | 含义 |
| --- | --- | --- |
| 00:40:28 | Windows Application Hang 事件 1002 记录旧 v15 的 CodaNativeLab.exe，类型 Unknown | 证明有历史挂起记录，不能归到本次进程 |
| 16:53:20 起 | 发布版 PID 8064，主窗口线程 19264，桥接 PID 6480。启动日志显示 240 Hz、RTX 3070 Ti | 后续转储和日志按同一 PID 对齐 |
| 17:33:48 至首次主动探测前 | 20 条 HANG 中 18 条为 `hung_api=1`，全部为舞台打开、播放、失焦、未最小化、WndProc 深度 0，心跳年龄仅 16–47 ms。13 条 PacerWait，3 条 Tick，FrameRender、PeekDispatch 各 1 条 | 阶段分散，采样时主循环刚有进展。其余两条见下文 |
| 19:51:54、19:52:14、19:52:23 | 第一次限时发送 WM_NULL 约 0.89 ms 返回，挂起标志 1 → 0。随后分别投递和发送空消息，标志均清除，安静约 2–2.5 秒又出现 | 消息本身会改变现场。后续复现用被动观察，不循环发送探针 |
| 19:53:36、19:53:45 | 收到鼠标移动后恢复，失焦后再报 HANG，心跳 32 ms，最后消息 0x02A3 | 与用户随后提供的截图时间吻合 |
| 19:54:25.949、29.194、30.356 | 先取三份小型转储，每次采集前后 `IsHungAppWindow=1`，均未最小化 | 下文给出系统调用和二进制参数 |
| 19:54:49 至 52 | 挂起标志持续为 1 时 UI 线程累计 CPU 增加约 47 ms。随后限时发送 WM_NULL 约 1.5 ms 返回，标志清除，此时窗口也已最小化。日志在 19:54:52 记录 RECOVERED | 无法单独区分最后一次恢复是探针还是最小化引起。67.529 秒是看门狗事件跨度，不能当作一次阻塞时长 |

原始证据在本机 `%LOCALAPPDATA%\CodaOmni\Windows` 下的 `hang-watchdog.log`、`logs\runtime.log` 和本次生成的 `hang-astra\hang-8064-*.dmp`。此前在应用数据和安装目录未找到对应历史转储。小型转储可能含用户数据，保留本机，不随代码或报告上传。

### 直接核对发布版

前两份转储的主线程指令均在 `win32u!NtUserMsgWaitForMultipleObjectsEx+0x14`。按 x64 展开信息，返回到 `user32!MsgWaitForMultipleObjectsEx+0x9e`，再到 `CodaOmni.exe+0x1bcb3d`。用本机发布版 PE 导入表和反汇编交叉核对，调用前的指令为 `mov r9d, 4EDh`，第 5 个参数为 4，随后通过 IAT 调用上述 API。即 `QS_ALLINPUT & !(QS_MOUSEMOVE | QS_TIMER)` 和 `MWMO_INPUTAVAILABLE`，精确对应 `gpu/pacing.rs` 的旧实现。该 EXE 的 SHA-256 为 `B99936331782A562833B2CBFD89C17C0DBF8997D888B5334CBCEA0E7C1E83E75`。

第三份主线程进入 `ntdll!NtDelayExecution`，经 `KERNELBASE!SleepEx` 返回到 `nvwgf2umx.dll+0x10c2a6`。采样变化排除了这几秒一直困在同一次消息等待的解释。单个驱动栈不能证明 GPU 死锁，也不能排除别的时段有独立卡顿。现场时间段没有查到对应的系统显示驱动恢复或休眠唤醒事件。

## 触发条件与修复

下列客户端路径相对 `clients/windows/NativeLab/src/`。

1. `model.rs:403–419` 中逐字歌词、滚动等使窗口持续动画。`window_loop.rs:399–450` 在可见动画时关闭主定时器。窗口被其他应用遮挡但尚未最小化时，仍可能持续绘制。
2. `main.rs:246–268,436–481` 每轮更新心跳、处理消息，再按节拍等待。失焦时目标约 33.3 ms。即使每轮都调用 PeekMessageW，也可能连续几秒取不到一条消息。
3. `d965044` 为降低鼠标移动带来的呈帧尖峰，去掉了鼠标移动和定时器唤醒。该掩码沿用到后来的绝对截止时间和后台 30 Hz 节拍。实测本机在这种等待下会判挂，收到消息、暂停动画或进入最小化轮询则容易恢复。实际触发取决于窗口焦点、动画和输入间隔，所以手动操作越频繁，越难复现。
4. 本次 `gpu/pacing.rs` 改为 `QS_ALLINPUT & !QS_TIMER`（0x4EF），只恢复 `QS_MOUSEMOVE`。原有 `pending_wait` 继续控制提前唤醒后的呈帧时间。未定时投递空消息、关闭系统检测或调整注册表。

[微软对 IsHungAppWindow 的说明](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-ishungappwindow)强调此接口反映系统判断且阈值可能改变。[消息等待 API 文档](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-msgwaitformultipleobjectsex)说明掩码决定可唤醒的输入类别。这里对掩码与判挂关系的结论来自本机对照实验。该机用户配置 HungAppTimeout 为 2000 ms，未修改，不假设所有 Windows 版本都使用相同判据。

### 复现及回归

在交互式 Windows 桌面从仓库根目录执行。手动测试建一个未显示的 STATIC 窗口，仅启动时投递一次 WM_NULL，之后循环 PeekMessageW 和真实 `wait_pacing(UNFOCUSED_PERIOD)`，另一线程每 100 ms 检查一次系统判挂。它验证判挂标志，不要求出现系统弹窗。

```powershell
cargo test --locked --manifest-path clients/windows/NativeLab/Cargo.toml quiet_animation_window_stays_responsive -- --ignored --nocapture --test-threads=1
cargo test --locked --manifest-path clients/windows/NativeLab/Cargo.toml -- --test-threads=1
```

| 同机实验 | 消息循环表现 | 判挂样本 |
| --- | --- | --- |
| 旧版等待函数，8 秒 | 170 轮，1 条消息 | 61/80 |
| 修改后，连续三轮 | 172、170、170 轮，各 1 条消息 | 0/80、0/80、0/80 |
| 独立 Win32 对照，循环内另加 5 ms 模拟绘制 | 原掩码及只去掉鼠标移动均持续运行 | 两组各 355/550 |
| 同一独立对照 | 完整掩码、只去掉定时器、旧掩码加 500 ms 定时器 | 三组各 0/550 |

仓库运行 npm run check 通过。NativeLab 默认 Rust 测试 420 通过、45 忽略、0 失败。慢速系统实验另行显式运行。新增常规测试保护完整输入位，并模拟一秒 1000 次提前唤醒，失焦时仍仅放行 30 帧。这个测试验证节拍算法，无法测出高轮询率鼠标在整机上的实际 CPU 成本。

## 为什么前几轮修复后仍会发生

`9e5a56c`、`6d9b6f0`、`da898c9` 分别处理了取消请求、线程隔离及监测等风险。它们保留了更早引入的等待掩码。旧排查大多寻找一次很长的阻塞，遗漏了单次等待都很短、系统仍持续判挂的情况。`watchdog.rs:224–274` 把系统标记和心跳超时用“或”合并，首次判挂后不重复记录同档样本。`after_ms` 包含整段标记持续时间，`last_msg` 仅指最近消息，容易把历史 WM_TIMER 或 PacerWait 误读成数分钟阻塞。

### 其他链路复核

| 链路 | 已核对的行为及剩余风险 |
| --- | --- |
| 消息泵、重入、显示变化 | `main.rs:70–187` 将媒体键、关闭、托盘恢复等转为 PostMessage。WM_DPICHANGED 可通过 SetWindowPos 同步重入，WM_SIZE 受 `window_loop.rs` 守卫约束，只标记重绘。显示器变化会刷新帧率。主循环无消息条数预算，持续灌入消息仍可延迟渲染。没有找到本次递归 SendMessage 的证据。 |
| D3D11、DXGI、DComp | `view.rs:197–216` 帧句柄等待 50 ms，`gpu.rs:542–569` 仅在超时或句柄异常时用非阻塞 Present，忙时主循环等 2 ms 重试。正常 Present、EndDraw、ResizeBuffers、Commit 和资源释放仍在 UI 线程，不能由 50 ms 约束。创建或渲染失败可退软件，BusyRetry 连续失败没有次数上限。 |
| 播放、COM、WebView2 | `main.rs` 初始化 STA，`media/output.rs:147–208` 在 MTA 工作线程管理 WinRT，退出用标志通知，Close 在后台。授权经 `online/engine.rs:530–541` 的 bridge-login 独立线程，`online/plugin_web_auth_window.rs` 自有 STA 消息泵，`signin/active.rs` 用 PostMessage 请求激活。 |
| 托盘、模态窗口、剪贴板 | `platform/tray/tooltip.rs` 在槽锁外调用 Shell_NotifyIconW，修改失败退避 5 秒，显式挂载和删除等待分别限制到 250、300 ms。TaskbarCreated 异步补挂。`platform.rs:327–441` 仍可同步弹出文件选择器、读二维码并操作剪贴板、调用 ShellExecuteW。编辑框 SendMessage 针对同线程控件。这些操作需要特定交互。 |
| 磁盘、曲库、退出 | `online/artwork.rs:310–384` 用内存索引和失败冷却。`covers.rs` 后台解码，`media/library.rs` 后台访问 core/library。启动仍读取偏好。退出有 500 ms 设置刷新及 1200 ms 会话收尾，`watchdog.rs:350–359` 对监测线程无超时 join，若其日志写入阻塞会拖慢退出。 |
| 桥接启动、崩溃、更新 | `online/engine.rs:76–103,266–285,409–436` 后台拉起子进程，独立线程持续排空 stdout，等待 READY 限 15 秒。生产 UI 通过零超时检测存活，重启间隔至少 60 秒。更新由 `online/release.rs` 的 Update 工作任务校验并启动安装器。现场桥接与主进程同时启动，未见对应崩溃重连。 |
| 网络、锁、背压 | 回环 HTTP 使用 TcpStream。连接 2 秒、写 10 秒、读切片 120 ms，另有读取总预算。取消在锁内取出流，锁外异步 shutdown。工作池接收锁不跨网络执行，UI 用 try_send 和每轮最多 48 次 try_recv。128 容量的返回队列满时后台 send 会等，未发现 UI 同步等该工作者的闭环。`server/bridge-rs/src/http/media_playback.rs` 的 404 与客户端 `online/transport.rs` 错误映射影响起播结果，无法解释无网络复现。 |

## 仍需跟进的独立问题

- **最小化时的两条记录。** 19:48:16 和 19:48:30 的心跳分别停了 3192、3842 ms，`hung_api=0 depth=0`，最近阶段 WndProc 却仅 301、381 ms。`platform/tray/popup.rs:329–366,455–469` 用 GetMessageW 运行嵌套循环，能继续处理主窗口 WM_TIMER，但没有更新外层心跳。这个模式与记录相符，缺少当时的弹窗状态和堆栈，不能定案。验证时最小化播放，打开托盘菜单停留 10 秒，再与文件选择器和无菜单对照，记录每层消息循环进度。
- **异步唤醒可能丢失。** `window_loop.rs:195–235` 先置 WAKE_PENDING，投递失败不回滚。`main.rs:277–281` 仅外层取到 ASYNC_WAKE 才清位。如果托盘嵌套泵先取出并 Dispatch，主 WndProc 也没有清位，后续通知可能一直被合并。外层 tick 和定时器可掩盖问题。另开测试覆盖菜单期间完成下载、关闭菜单、再完成第二次下载，检查第二次是否能主动唤醒。建议在实际消费处确认、投递失败回滚并补一次退出后的轮询。
- **发布验证。** 用同一台机器、相同歌曲和帧率配置，分别运行旧版和修复版。保持逐字歌词舞台可见，切到另一应用，不触碰播放器至少 10 分钟，再切前台、最小化、恢复，重复三次。比较系统标志、交互延迟和日志，再测高频鼠标、切屏、睡眠唤醒和驱动恢复。修复版不应再出现短心跳伴持续判挂，鼠标移动时需比较 CPU、帧率和输入延迟。本次未替换用户安装版，尚未完成整机长跑。
- **如再遇真阻塞。** 在外部诊断进程先记 HWND 所属 PID/TID、心跳年龄、前后台、嵌套深度和各阶段计数。连续异常时先间隔约 1 秒取三份小型转储，再做限时 WM_NULL 探测。用匹配的二进制和私存符号展开主线程与持锁线程。若同一调用持续不动且探针超时，按该栈定位。若栈在变且探针立即返回，优先查系统判挂条件。不要把探针做成周期性保活。
