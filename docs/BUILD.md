# 全平台原生构建与验证指南

本指南覆盖 `Coda-Omni` 全部原生端点的环境要求、构建命令与自动化校验方式。

## 1. 全仓统一门禁与 Core / Bridge / Web（Node.js >= 20、Python >= 3.10、Rust Stable）

```bash
# 安装工作区依赖
npm install

# 构建零依赖本地 Rust 桥接网关（支持多平台开箱发现、热门热搜与 QQ/微信/网易云/B 站合规扫码登录）
cargo test --manifest-path server/bridge-rs/Cargo.toml
cargo build --release --manifest-path server/bridge-rs/Cargo.toml

# 启动本地桥接网关（http://127.0.0.1:4318）与原生 Web 端（http://127.0.0.1:5173）
npm run dev

# 一键运行全仓门禁（check_repo.py + TypeScript 类型检查 + core/bridge 测试 + Web 构建）
npm run check
```

分步执行命令：

```bash
python tools/check_repo.py           # 目录边界、600 行红线、LF/UTF-8、中文头、防 WebView 套壳、小程序派生同步
npm run typecheck                    # core / server/bridge / clients/web 类型检查
npm test                             # core 单元测试 + bridge 插件沙盒全链路集成测试
npm run build                        # 构建 core、bridge 与 web 生产产物
```

## 2. Windows x64 离线完整版

在 Windows 10/11 安装 MSVC C++ 构建工具、Windows SDK、Rust stable MSVC、.NET 10 SDK 和 Python 3.12 或更高版本。仓库根目录运行下列命令可执行四个 Rust 工程的测试、Windows 行为回归并生成 Full 安装包。构建需要联网获取依赖，安装和本地播放无需联网。

```powershell
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-release"
```

产物包含一个 Full 安装程序和一份文件清单。可通过 `--previous-manifest <上版清单>` 生成差异数据，只有节省下载量时才会输出 `.codadelta`。不要直接运行差异数据。构建会在隔离目录验证完整解包和增量重建，不注册应用。详见 [Windows 架构和升级说明](../clients/windows/README.md)。

## 3. Linux 原生桌面端（`clients/linux/` · Python 3.10+ / GTK4 / Libadwaita / GStreamer）

```bash
# 校验语法与核心单元测试（无需桌面会话）
PYTHONPATH=clients/linux/src python -m compileall -q clients/linux/src clients/linux/tests
PYTHONPATH=clients/linux/src python -m unittest discover -s clients/linux/tests -v

# 在安装 python3-gi / gir1.2-adw-1 / gir1.2-gst-plugins-base-1.0 的 Linux 桌面环境启动
PYTHONPATH=clients/linux/src python -m coda_omni_linux.app
```

## 4. Android 与 Wear OS 原生端（`clients/android/` · JDK 17 + Android SDK 35 + Gradle 8.10+）

```bash
cd clients/android
gradle :shared:test :app:assembleDebug :wear:assembleDebug
```

## 5. Apple 全端原生工程（`apple/` · macOS + Xcode 15+ + XcodeGen）

支持 **iOS / iPadOS / iPod touch（最低 iOS 15.0，完整兼容末代 iPod touch 7 代）**、**macOS 13.0+** 与 **watchOS 9.0+**。

```bash
cd apple
brew install xcodegen
xcodegen generate
xcodebuild -project CodaOmni.xcodeproj -scheme CodaOmniMac -configuration Debug CODE_SIGNING_ALLOWED=NO build
xcodebuild -project CodaOmni.xcodeproj -scheme CodaOmniTests -destination "platform=macOS" -configuration Debug CODE_SIGNING_ALLOWED=NO test
xcodebuild -project CodaOmni.xcodeproj -scheme CodaOmniIOS -sdk iphonesimulator -destination "generic/platform=iOS Simulator" -configuration Debug CODE_SIGNING_ALLOWED=NO build
xcodebuild -project CodaOmni.xcodeproj -scheme CodaOmniWatch -sdk watchsimulator -destination "generic/platform=watchOS Simulator" -configuration Debug CODE_SIGNING_ALLOWED=NO build
```

## 6. 全平台原生小程序（`miniapps/{wechat,alipay,douyin}/`）

`miniapps/wechat/` 为唯一手工维护主源，修改后执行派生工具自动同步支付宝与抖音工程：

```bash
python tools/build_miniapp_targets.py          # 自动派生 miniapps/alipay 与 miniapps/douyin
python tools/build_miniapp_targets.py --check  # 校验派生目录是否与主源完全一致
node --test tools/test_miniapps.mjs            # 运行微信/支付宝/抖音与快应用运行时逻辑及 Bridge 联调测试
```

随后分别使用微信开发者工具、支付宝小程序开发者工具、抖音开发者工具导入对应目录调试。

## 7. 全平台原生轻应用（`miniapps/{quickapp,harmonyos-atomic}/`）

- **安卓快应用（`miniapps/quickapp/`）**：使用 `hap-toolkit` 或「快应用 IDE」打开并运行 `npm install && npm run build`。
- **鸿蒙元服务（`miniapps/harmonyos-atomic/`）**：使用 **DevEco Studio 5.0+（HarmonyOS NEXT API 12+）** 打开工程、配置签名并运行至模拟器或真机（同步支持 2×4 桌面元服务播控卡片）。
