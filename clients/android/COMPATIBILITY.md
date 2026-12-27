# Android 窗口与原生库回归

应用根据 Jetpack WindowManager 报告的分隔折痕和完全遮挡的铰链，把主界面与弹窗安排在可见面积最大的连续区域。横跨整片窗口的多条折痕也参与计算。展开时如无分隔，可使用整个窗口。系统未报告的折痕、局部遮挡、厂商外屏启动白名单和跨屏接力行为仍需相应设备验证。

窗口宽高按可用 dp 计算。可用高度小于 360 dp 时，底栏改成四个标签和一个播放入口。有曲目时进入播放页，空队列时打开队列。宽度至少 480 dp 且超过高度的 1.1 倍时，播放页使用横屏舞台。搜索、播放状态和歌词浏览位置不依赖机型名。

## 测试矩阵

以下为 Android 手机和平板模块的测试范围。尺寸按宽 × 高排列，密度为 Android 像素与 dp 之比。

| 窗口或设备形态 | 测试输入 | 验证内容 |
| --- | --- | --- |
| 窄外屏、小屏、普通长屏 | 280×760、320×480、360×800、360×880 | 搜索长文本、选中标签及点击区 |
| 小阔屏、近方屏、翻盖 | 412×580、420×560、560×420、640×640、320×320 与 360×880 切换 | 旋转、窗口重排和输入保留 |
| 书本内折与外折、阔折叠 | 704×768 ↔ 768×704、420×560 → 840×560、466×678 ↔ 890×626、626×890 | 按窗口变化模拟展开、合拢与旋转 |
| 分屏、低高度横屏、平板 | 320×360、480×240、820×320、1366×900 | 密度 1、1.5、2、2.5、3，字体最高 2 倍，底栏按钮互不覆盖 |
| 双屏、半折书本和桌面 | 800×720 中间 20 px 铰链、720×800 水平零宽折痕、下方被键盘覆盖 | 单边布局、键盘改变可用面板、弹窗滚动确认 |
| 三折多阶段 | 360 → 720 → 1080 → 360，另注入两条纵向遮挡和横纵交叉折痕 | 独立计算可见区，检查输入与标签保持 |
| 播放、评论及登录 | 320×360、640×240、双屏、232 dp 宽验证码表单和 128 dp 高评论区 | 切换歌词与播放、队列拖柄与删除触区、随笔发送、验证码输入框 |
| 首页、新发现、搜索、本地音乐 | 320×290 大字、480×268 和 480×106 | 滚动到底部操作、筛选项与底栏分离、短窗口输入框高度 |

[Apple 的 iPhone Duo 技术规格](https://support.apple.com/en-us/148588)列出外屏 5.4 英寸、1398×2034 像素、460 ppi，内屏 7.6 英寸、1878×2670 像素、430 ppi。测试把像素尺寸各除以 3，内屏另交换宽高。此处仅借用长宽比，未推算 iOS 点数或模拟 iOS 原生安全区、系统键盘和生命周期。

## 复现

在 `clients/android` 下使用 JDK 21、Gradle 8.10.2 和 Android SDK 36。首次运行离屏测试需要 Robolectric 的 Android 14 和 15 运行库。已缓存依赖时可给 Gradle 加 `--offline`。

```sh
gradle :app:testDebugUnitTest --tests '*Adaptive*'
gradle :app:testDebugUnitTest :shared:testDebugUnitTest :app:lintDebug :shared:lintDebug
gradle :app:assembleDebug :app:assembleDebugAndroidTest
python check_apk.py app/build/outputs/apk/debug/app-debug.apk
zipalign -c -P 16 -v 4 app/build/outputs/apk/debug/app-debug.apk
aapt dump badging app/build/outputs/apk/debug/app-debug.apk
```

`AdaptiveWindowTest` 在一个组合内连续切换 27 个窗口，另对折痕区间做独立断言。`AdaptivePanelsTest` 使用 Robolectric 原生图形模式，以便圆角裁剪区域内的坐标点击经过路径命中测试。多密度、多种窗口和字体的取值为抽样组合，未做所有排列的穷举。

在专用测试设备上将下列 `SERIAL` 换为目标序列号。设备测试使用临时目录中的离线测试插件和 0.5 秒静音 WAV，无需下载真实音乐、插件或登录账号。

```sh
adb -s SERIAL install -r -g app/build/outputs/apk/debug/app-debug.apk
adb -s SERIAL install -r app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s SERIAL shell am start -W -n dev.codaomni.android/.MainActivity
adb -s SERIAL shell am instrument -w -e class dev.codaomni.android.NativeCompatibilityTest dev.codaomni.android.test/androidx.test.runner.AndroidJUnitRunner
adb -s SERIAL shell am instrument -w -e class dev.codaomni.android.NavigationDrawerTest dev.codaomni.android.test/androidx.test.runner.AndroidJUnitRunner
```

## 核验边界

- 本轮通用 Debug APK 的最低 API 为 26，目标 API 为 35。ARM64、ARMv7、x86_64 和 x86 均含 QuickJS 及 AndroidX 图形路径库。脚本核对 ELF 类型、架构和加载段，另对 64 位库检查 16 KiB 对齐。分包可加 `--abi arm64-v8a` 等参数逐包检查。
- 开发期间在独立 API 35 x86_64 模拟器运行。SwiftShader 和 NVIDIA 宿主图形转译均通过离线插件搜索、图形库加载与 Media3 静音播放，后者另通过抽屉导航。原生测试只覆盖该架构和这些场景。后续短屏搜索及底栏调整用离屏回归验证。
- 仍需在合并包复测真实的 API 26、ARM 设备、16 KiB 内核、低内存设备、不同移动 GPU、厂商折叠接力、原生多窗口、异形刘海、蓝牙和后台播放。还应验证带真实数据的专辑与歌手详情、账号授权、系统文件选择器、进程被回收后的恢复和 TalkBack。未对这些场景给出真机通过结论。
