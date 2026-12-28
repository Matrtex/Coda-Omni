# 缺陷跟踪

## #146 · Windows 停止生成、上传、引用或优先下载 .codadelta，统一改为完整包自动更新

**基线与状态**　基线 `origin/main`（`a0560798`，`v0.1.18`），在 `5601cc1f` 基础上追修补齐正式通道自动检查应用版本、主界面醒目提示与确认弹窗、Bridge 精确 Full 匹配；已在分支 `drydraft/windows-full-update` 完成代码、CI、文档与隔离回归验证，已本地提交待复审，未开 PR、未发布、未部署、未改标签，未触碰历史发行或本机真实安装/用户数据。

**变更范围**
- **构建与发布脚本**：`tools/build_windows.py` 移除 `--previous-manifest` 参数、`previous` 差异生成路径、`.codadelta` 产物及临时差分包构建，仅输出并校验 `*-Windows-x64-Full-Setup.exe` 与 `*-Windows-x64-manifest.json`（保留 `coda-manifest.json` 安装清单与 `/VERIFY` 校验，并支持复用 `CARGO_TARGET_DIR` 增量编译）；同步更新 `tools/build_native_lab.py` 与 `tools/measure_native_lab.py`。
- **CI 流水线**：`.github/workflows/release.yml` 移除 `windows-release` 阶段的多余上版基线下载（`gh api .../releases/latest` + `previous.json`）及 `GH_TOKEN` 依赖，并在 `windows-release` 与 `publish` 阶段均增加零 `*.codadelta` 与预期 Full/manifest 资产门禁；`.github/workflows/build-native-platforms.yml` 同步更新步骤名称并增加零 `.codadelta` 与 Full/manifest 资产断言。
- **Bridge 严格精确匹配**：`server/bridge-rs/src/http/update/assets.rs` 新增 `select_windows_full()` 严格校验三段语义化版本、`tag == v{latest}`、官方 URL、精确文件名 `Coda-Omni-{latest}-Windows-x64-Full-Setup.exe`、非零体积与 64 位 SHA-256 摘要，并显式排除 `.codadelta`；`server/bridge-rs/src/http/update.rs` 在 Windows 检查更新时仅返回通过 `select_windows_full()` 的官方完整包并限定可下载白名单，错包、错版本、缺摘要或非法摘要一律返回空资产与空下载白名单，`POST /api/update/download` 对 `.codadelta` 与未验证包返回 `403`，同时兼容忽略旧版（`0.1.18`）手动检查携带的 `delta=true` 参数。
- **Windows 正式通道自动检查与主界面醒目提示**：`clients/windows/NativeLab/src/online/release.rs`、`engine.rs`、`main.rs`、`network.rs`、`shell.rs`、`panel.rs`、`panel/app_update.rs`、`pages/settings.rs`、`sidebar.rs`、`sidebar/header.rs`、`view/retain.rs` 实现正式通道（`LAB=false`）在 Bridge 就绪后异步限频自动检查应用版本（启动延迟 4 秒、常规 6 小时、失败重试 30 分钟），完全独立于插件目录刷新与热刷新（不依赖已装插件、不共用 `busy` 与任务组）；发现新版本后自动弹出 `Panel::AppUpdate` 确认弹窗，并在主界面侧栏顶部展示可一键唤起确认的「发现新版」徽标、左下角设置图标展示红点角标、设置页「关于与更新」保留完整状态与手动入口；必须经用户明确点击「更新并重启」后才下载完整包、校验 SHA-256 并静默安装重启；取消（「暂不更新」/ `Esc` / 背景点击）不下载、保留主界面徽标/设置页手动入口且同会话（含 Bridge 重连后）不对同一版本重复弹窗；在途检查与下载防并发合并；离线或错包缺摘要时自动检查静默无打扰，手动检查给出明确状态；`LAB=true` 测试通道跳过自动检查与正式安装。同步移除 `CodaOmni.Windows` 遗留 `.codadelta` 引用。
- **文档与升级说明**：更新 `clients/windows/README.md`、`docs/BUILD.md`、`docs/bridge-api-contract.md`、`docs/ARCHITECTURE.md`、`docs/WINDOWS_MIGRATION.md` 与本文件，明确说明 **`v0.1.18` 首次升级至新版本需在「设置 → 关于与更新」手动点击一次「检查更新」**，升级后即自动启用后台限频检查与主界面醒目提示。

**隔离验证证据**
1. **无人点击自动提示、取消、跨 6 小时复查、防重、防并发与独立性**：`NativeLab` `online::release::tests::auto_check_prompts_without_click_and_cancel_prevents_download_and_repeat`、`open_panel_receiving_newer_version_does_not_reprompt_and_retract_clears_badge` 与 `confirm_downloads_verified_full_and_recovers_on_launch_or_download_failure` 通过真实本机回环 TCP 模拟 Bridge 实测：0 插件状态下（`LAB=false`）Bridge 就绪到点后无需任何点击自动请求 `/api/update/check?platform=windows&currentVersion=0.1.18`（无 `delta` 参数）并弹出 `Panel::AppUpdate`，下载请求计数保持 `0`；插件热刷新不清除 offer 或干扰更新态；点击「暂不更新」后关闭弹窗、不下载、保留主界面「发现新版」与设置页入口；保留旧 offer 跨过 6 小时周期复查时，同版本 `0.1.19` 由 `prompted_version` 独立去重不重复弹窗，远端出现更高版本 `0.1.20` 更新 offer 并仅弹一次（旧面板已开着展示时同步消费新版本待提示，关闭后再 tick 不重弹），远端撤回版本（`up_to_date`）或标签仍在但有效 Full 撤包（`BAD`）时自动清角标/关弹窗，而暂时离线保留旧角标；用户确认后防双击并发，下载中断或启动失败恢复入口并重排 30 分钟退避，清单不匹配（`BAD`）退回「检查更新」并重排 30 分钟退避。
2. **离线无打扰与错包缺摘要**：`NativeLab` `offline_and_bad_asset_auto_check_stay_silent_while_manual_reports_and_dedups` 验证离线及空/缺摘要响应下自动检查零弹窗、零 Toast、零文案污染且受重试限频保护，同时验证在途自动检查与手动检查合并为单次请求、手动检查明确提示错误；`bridge-rs` `update::tests::check_update_picks_exact_official_full_and_rejects_bad_assets` 与 `update::assets::tests::verified_rejects_missing_or_invalid_digest_and_zero_size` 覆盖错版本包前置、非 Full 包、缺摘要、非法摘要、非官方 URL、零体积与 `.codadelta` 全部拒绝。
3. **0.1.18 手动检查与安装回滚**：`bridge-rs` `check_update_query_ignores_legacy_delta_flag` 与 `update_full_only_test.rs` 验证兼容忽略旧版 `delta=true` 且 `POST /api/update/download` 对 `.codadelta` 与未验证包均返回 `HTTP 403`；`Installer` 26 项非 ignored 测试全过（含 `full_upgrade_from_0_1_18_preserves_data_and_rolls_back_on_failure`、`rollback_does_not_overwrite_unrelated_data`、`rollback_restores_files_when_a_late_step_fails`、`corrupt_incomplete_and_unlisted_files_fail_closed`、`tests_migration` 与 `tests_running`），复用既得真实 `Full-Setup.exe` 已验 `/VERIFY` 正反例与零 `.codadelta` 资产。
4. **全仓门禁**：增量复用 `C:\CodaUnified-07ffb9b49a83\target` 跑通 `bridge-rs`、`NativeLab`（含 `LAB=false` 默认模式及 `native-lab` 特性校验）、`Installer`、`core/native`、`core/library` 全量 Rust 测试与 `npm run check`（`check_repo.py`、`typecheck`、`core`/`bridge`/`web` 单测、`vite build`）。

**C 盘空间记录（复用 `C:\CodaUnified-07ffb9b49a83\target`，不重复打包、不清理宿主机数据）**
- 追修前及构建测试前后均核对 C 盘可用空间并记录在交付报告中（全程远高于 10% 警戒线）。

**验证限制**
- 未修改历史 GitHub Release（`v0.1.18` 保留原资产），未开 PR、未发布、未部署、未改标签；未对本机真实 `HKCU` 安装登记或真实用户数据执行实机 `/SILENT /RESTART` 覆盖安装，真实线上 GitHub Release 自动升级与 GitHub Actions `windows-latest` 托管覆盖安装流水线待复审合并与发版后验证。
