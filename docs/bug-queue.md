# 缺陷跟踪

## #146 · Windows 停止生成、上传、引用或优先下载 .codadelta，统一改为完整包自动更新

**基线与状态**　基线 `origin/main`（`a0560798`，`v0.1.18`）；已在分支 `drydraft/windows-full-update` 完成代码、CI、文档与隔离回归验证，已本地提交，未开 PR、未发布、未触碰历史发行或本机真实安装/用户数据。

**变更范围**
- **构建与发布脚本**：`tools/build_windows.py` 移除 `--previous-manifest` 参数、`previous` 差异生成路径、`.codadelta` 产物及临时差分包构建，仅输出并校验 `*-Windows-x64-Full-Setup.exe` 与 `*-Windows-x64-manifest.json`（保留 `coda-manifest.json` 安装清单与 `/VERIFY` 校验，并支持复用 `CARGO_TARGET_DIR` 增量编译）；同步更新 `tools/build_native_lab.py` 与 `tools/measure_native_lab.py`。
- **CI 流水线**：`.github/workflows/release.yml` 移除 `windows-release` 阶段的多余上版基线下载（`gh api .../releases/latest` + `previous.json`）及 `GH_TOKEN` 依赖，并在 `windows-release` 与 `publish` 阶段均增加零 `*.codadelta` 与预期 Full/manifest 资产门禁；`.github/workflows/build-native-platforms.yml` 同步更新步骤名称并增加零 `.codadelta` 与 Full/manifest 资产断言。
- **Bridge 与 Windows 客户端**：`server/bridge-rs/src/http/update/assets.rs` 移除 `select_delta` 并在 `verified()` 显式排除 `.codadelta`；`server/bridge-rs/src/http/update.rs` 始终返回 `Full-Setup.exe`、`POST /api/update/download` 对 `.codadelta` 直接返回 `403`，同时兼容忽略旧客户端（如 `0.1.18`）携带的 `delta=true` 查询参数；`clients/windows/NativeLab/src/online/release.rs` 与 `clients/windows/CodaOmni.Windows/` 移除 `delta=true` 查询及 `.codadelta` 接收/回退逻辑，仅接受并校验官方 `Full-Setup.exe`（保留 `online/updates.rs` 自动检查、SHA-256 与文件锁校验、静默覆盖升级及 `Installer` 清单兼容与事务回滚）。
- **文档同步**：更新 `clients/windows/README.md`、`docs/BUILD.md`、`docs/bridge-api-contract.md`、`docs/ARCHITECTURE.md`、`docs/WINDOWS_MIGRATION.md` 与本文件。

**隔离验证证据**
1. **0.1.18 无增量升级**：核对 `git tag v0.1.18` 源码（`assets.rs` 在发布清单不含 `.codadelta` 时 `select_delta` 直接返回 `None`，`release.rs` 接收 `Full-Setup.exe`）；`server/bridge-rs` 单测 `check_update_picks_full_setup_and_never_exposes_codadelta` 与 `check_update_query_ignores_legacy_delta_flag` 通过；`Installer` 新增 `full_upgrade_from_0_1_18_preserves_data_and_rolls_back_on_failure` 覆盖无 `base` 基线的 0.1.18 -> 0.1.19 全量覆盖升级。
2. **新端全量更新与拒绝 `.codadelta`**：`NativeLab` 单测 `online::release::tests::rejects_codadelta_and_accepts_only_full_setup` 验证查询不含 `delta`、仅放行 `Full-Setup.exe` 且拒绝 `.codadelta`；`bridge-rs` 集成测试 `tests/update_full_only_test.rs` 及真实构建出的 `coda-bridge.exe` 隔离实跑均验证 `POST /api/update/download` 携带 `.codadelta` 返回 `HTTP 403`，`/api/update/status` 保持 `idle` 且不创建 `updates/` 目录。
3. **数据保留与失败恢复/回滚**：`Installer` 26 项非 ignored 测试全过（含 `full_upgrade_from_0_1_18_preserves_data_and_rolls_back_on_failure`、`reinstall_and_delta_recover_only_the_registered_manifest`、`uninstaller_entry_cannot_authorize_other_changes`、`corrupt_incomplete_and_unlisted_files_fail_closed`、`rollback_does_not_overwrite_unrelated_data`、`rollback_restores_files_when_a_late_step_fails`、`tests_migration` 与 `tests_running`）；对真实打包产物执行 `/VERIFY` 正例（退出码 `0`，解包 7 文件）与 1-bit 篡改反例（退出码 `1`，目标空目录残留 0 文件）。
4. **发布资产与 CLI 校验**：`tools/build_windows.py --test` 仅生成 2 个产物——`Coda-Omni-0.1.18-Windows-x64-Full-Setup.exe`（`5,002,472` 字节，SHA-256 `60c7a0746f833585d6d20d386be5a6e3c2ca94181549f430f55b65c2bb6b893e`）与 `Coda-Omni-0.1.18-Windows-x64-manifest.json`（`547` 字节，SHA-256 `fc1ae70b2061b5acebbdb1f2c0fa19a19f05ce9e7d6873f4c6d13982d24642ae`），零 `.codadelta`；PE 零 .NET/VC 依赖、7 档应用图标逐帧一致；传入已移除的 `--previous-manifest` 由 `argparse` 拒绝（退出码 `2`）。
5. **全仓门禁**：`tools/build_windows.py --test`（`bridge-rs` 46 单测 + 56 集成测试、`NativeLab` 474 常规 + 10 隔离 Bridge 集成、`Installer` 26 项、`core/native` 22 项、`core/library` 4 项）全过；`npm run check`（`check_repo.py` 908 文件、`typecheck`、`core` 9/9、`bridge` 8/8、`web` 10/10、`vite build`）全过；WPF 参考工程 `dotnet build` 0 警告 0 错误。

**C 盘空间记录（复用 `C:\CodaUnified-07ffb9b49a83\target`，未清理或迁移宿主机数据）**
- 初始检查：`24.68 GiB` 可用（`451.95 GiB` 已用）；`bridge-rs` 首次增量编译后 `22.74 GiB` 可用；`build_windows.py --test` 期间宿主机外部空间变动后回升至 `49.19 GiB` 可用；`npm ci --prefer-offline && npm run check` 后 `52.95 GiB` 可用；`dotnet build` 后 `52.94 GiB` 可用。

**验证限制**
- 未更改历史 GitHub Release（如 `v0.1.18` 仍含既有资产），未发布新 Release，未对真实 `HKCU` 安装登记或真实用户数据目录执行真实 `Full-Setup.exe /SILENT /RESTART` 覆盖安装；真实端到端从线上 GitHub Release 自动升级与 GitHub Actions `windows-latest` 托管覆盖安装流水线须待后续发版与 CI 运行验证。
