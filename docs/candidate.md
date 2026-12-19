# 候选版本核对

**[1.0.0](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) 已于 2026-12-19 发布。** 标签 `v1.0.0` 指向 [7a7d895](https://github.com/Yui100901/secret-vault/commit/7a7d8953f36eaf1459f600865b61bc365d0e477d)。[#67](https://github.com/Yui100901/secret-vault/issues/67) 记录每轮冻结范围，[#70](https://github.com/Yui100901/secret-vault/issues/70) 单独记录各平台的放行决定。合入开发分支、测试通过或分发测试包均不代表正式签收。

## 确定同一份源码

本次从 [0.14.3 的最后一轮设备验收](https://github.com/Yui100901/secret-vault/commit/4389a06f3f5aec34336560fc3db82fd7f527043c) 递增版本。下列命令供干净检出与 CI 核对，已通过且与本轮变更无关的设备场景沿用原记录。后续版本请改用相应基线。浅克隆先获取目标对象。

```sh
git status --porcelain
git rev-parse HEAD 'HEAD^{tree}'
node scripts/check-build.mjs --previous 4389a06f3f5aec34336560fc3db82fd7f527043c
node --test scripts/check-build.test.mjs scripts/android/apk.test.mjs scripts/permissions.test.mjs scripts/release-files.test.mjs
pnpm install --frozen-lockfile
pnpm run check
pnpm run test:ui
cargo fmt --all -- --check
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -p vault-core -- --test-threads=2
pnpm run build:desktop:debug
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib --features tauri/custom-protocol
git diff --exit-code HEAD -- pnpm-lock.yaml Cargo.lock src-tauri/Cargo.lock
```

- 使用仓库指定的 Node.js 24、pnpm 11.25.0 和稳定版 Rust。`test:ui` 会先执行生产构建，再用 Chromium 测试模拟的原生命令。核心测试中忽略的 `installed_vault` 只在隔离的 Linux 和 macOS 安装任务中执行。
- `Verify Secret Vault` 在 PR 或主分支变更版本时比较基线，手动运行可填写上一版标签。核对应用标识、前端、两份 Cargo 清单与锁文件、各平台配置。0.14.3 到首份 1.0.0 候选的 Android versionCode 从 14003 递增为 1000000，macOS 构建号从 17 递增为 18。[#127](https://github.com/Yui100901/secret-vault/issues/127) 的首次修复对应 1000001 和 19，实际 APK 在系统选择器返回时仍会锁库。加入后台保护设置（[#128](https://github.com/Yui100901/secret-vault/issues/128)、[#129](https://github.com/Yui100901/secret-vault/issues/129)）后分别递增到 1000002 和 20。进一步修复 WebView 暂停时丢失表单的问题后，分别使用 1000003 和 21。旧包只保留核查记录，禁止混用不同构建的包和摘要。应用标识仍为 `com.yui100901.secretvault`。安装任务还会检查实际 APK 和 APP。
- 将本轮拟发布平台安装任务摘要中的工作树与目标提交的 `git rev-parse '<目标提交>^{tree}'` 比较。PR 的合并测试提交可能与分支头不同。工作树不同、缺少任何目标任务或更换签名时，重新构建并复测受影响的范围。记录运行链接、尝试次数、工具版本、制品编号、各文件名、字节数、签名方式及 SHA-256。制品压缩包的摘要不能替代安装文件摘要。
- 逐项核对两套 Cargo 依赖与 pnpm 锁文件的安全公告，记录检查日期、来源、受影响版本、可达性、处置及复测。可在联网的审查环境执行 `pnpm audit`、`cargo audit` 和 `cargo audit --file src-tauri/Cargo.lock`。缺少公告数据时标记待验。本轮由维护者结合技术记录复核，具体范围和未验证项见 [#63](https://github.com/Yui100901/secret-vault/issues/63) 和 [#65](https://github.com/Yui100901/secret-vault/issues/65)。没有独立第三方审计结论。

## 2026-12-18 候选依赖核对

本轮未改变第三方依赖。pnpm 11.25.0 对 134 个依赖执行审计，未报告公告。cargo-audit 0.23.0 按 [RustSec 快照](https://github.com/RustSec/advisory-db/tree/79da0be5562ad9d0ef2455b2ec0144c376375db4) 的 1,659 条公告检查两份锁文件，均因下表中的 curve25519-dalek 公告返回非零状态。另按 crates.io 索引检查合并去重后的 500 项注册表依赖，摘要与锁文件相符，未发现已撤回版本。实际目标依赖树、风险判断及复查条件记录在 [#67](https://github.com/Yui100901/secret-vault/issues/67)。

| 公告 | 本轮处理与复验 |
| --- | --- |
| [SQLite](https://rustsec.org/advisories/RUSTSEC-2026-0459.html) | 沿用已核对的 rusqlite 0.41.1 和 libsqlite3-sys 0.39.1。两份锁文件版本一致，未改变库格式。本次审计未报告该公告。 |
| [curve25519-dalek](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) | 两份锁文件仍包含 4.1.3，审计工具仍会报告。当前仅由 x25519-dalek 引入，使用稳定版 Rust。公告说明 X25519 的运算不受影响。变更上游依赖、工具链或算法时重新检查，保留告警。 |
| [chrono](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) | 应用端锁文件的 serde_with 引用 chrono 0.4.46，属于停止维护提醒。后续跟踪上游依赖变化，签收前复核实际目标依赖树。 |

## 兼容性与设备验证

Windows 和 Android 推荐使用最新正式版，不建议继续使用 0.x。日常验收以当前版本和本次变更为准。Windows 真实旧版升级记录见 [#51](https://github.com/Yui100901/secret-vault/issues/51)。无需逐个重测 0.x 版本。安装、覆盖升级、加密迁移、恢复和失败时保护原库的检查仍按受影响范围执行。CI 的 0.0.0 基线是用同一份源码生成的低版本安装包，只用于验证安装流程。

**按需复核 v0.2.0。** 涉及旧库读写、迁移格式或具体升级问题时，可手动运行 `Verify Secret Vault` 并勾选 `legacy_v020`，或在包含提交 `bc51f21` 的本地仓库执行 `bash scripts/compatibility/test-upgrade.sh`。[脚本](../scripts/compatibility/test-upgrade.sh)在临时目录创建虚构库，只操作副本，核对迁移、改密、重启、快照恢复和原库完整性。普通 PR 和主分支推送默认跳过这项历史检查。

升级前保留原库和一份已验证可恢复的加密备份。旧库和迁移文件的区别见[格式表](user-guide.md#导入与迁移)。改密前的整库快照仍需当时的主密码，迁移文件仍需独立的文件口令。JSON 包含完整明文，CSV 仅适合交换部分字段。

| 范围 | 环境与运行时 | 既有证据与未验项目 |
| --- | --- | --- |
| 重点验收 | Windows 10 22H2 x64，已安装 WebView2 | [标准用户实测](https://github.com/Yui100901/secret-vault/issues/51)覆盖未签名 EXE、免安装 ZIP、升级、卸载、恢复、用户隔离、锁屏、用户切换、睡眠及休眠。认证以主密码为准，Windows Hello 未验证 |
| 待补测 | Windows 11、全新 Windows 系统、缺少 WebView2 的系统 | 全新系统和缺少运行时时的安装引导另排，整机断网与断网提示未验证。仅在托管机模拟应用窗口离线，见 [#122](https://github.com/Yui100901/secret-vault/issues/122) |
| 重点验收 | Android 10+ ARM64，系统 WebView | [Android 17 真机](https://github.com/Yui100901/secret-vault/issues/3)覆盖同证书升级、指纹重试和恢复、文档选择器、后台、锁屏及双向迁移。Android 15 仅有 x86_64 模拟器记录。其他系统组合未验证，APK 的安装下限不等于支持范围 |
| 1.0 试用，完整签收待办 | Ubuntu 24.04 amd64，WebKitGTK 4.1 | X11 与 Wayland 会话通知和多用户隔离 |
| 1.0 试用，完整签收待办 | macOS 12+ Apple Silicon，系统 WebKit | Finder 启动、系统拦截提示、未来的公证下载、锁屏及真实双向迁移 |

以上实测对应各工单列出的开发构建。候选文件另核来源、版本、签名状态、摘要与受改动影响的范围。

Android 临时签名会变化。卸载会删除本地数据，先在应用外保存加密备份并在其他设备验证。只用虚构数据完成[隔离恢复演练](rollback-drill.md)。目标平台分发核验、设备验证、独立复核或恢复证据缺失时，保留该项待验。禁用真实密码库作为测试输入，公开记录中不附凭据、密文文件或屏幕内容。

## 1.0 分发核对

1. **Windows 与 Android 重点验收。** 按[分发与签名步骤](signing-windows-android.md)核对同一候选树生成的未签名 Windows x64 EXE 和免安装 ZIP、固定签名 Android ARM64 APK。逐个记录最终文件的摘要与验收结果。旧版验收、模拟器、相同文件名或仅仅重新命名的旧包都不能替代最终包验证。
2. **Linux 与 macOS 一起提供试用。** 对 Ubuntu amd64 DEB、Apple Silicon DMG 和 APP.ZIP 核对来源、架构、版本、可用的安装测试和签名状态。明确 Linux 未签名、macOS 临时签名且未经公证。这两端可以试用，尚未经过大量测试，可能存在问题。完整实机验收和稳定分发签名另行跟进。
3. 在一个新的目录只放六个已核对的原文件。签名、更换文件或重新构建后均需重新核对受影响的文件。取各自经过复核的最终摘要文件，独立于上述目录保管。Windows 两份，Android 固定签名后一份，Linux 一份，macOS 两个文件共一份。参考[中英文附件表](release-1.0.md)。
4. 以下示例用 `stage` 表示六个文件所在的目录，`reviewed` 存放复核后的摘要。工具读取当前检出的版本，在文件名、文件集合、大小非零和全部 SHA-256 一致时新建 `SHA256SUMS`，不覆盖现有清单。将打印的清单摘要与签收记录一起保存。

```sh
node scripts/release-files.mjs --write stage reviewed/setup.sha256 reviewed/portable.sha256 reviewed/android.sha256 reviewed/linux.sha256 reviewed/macos.sha256
node scripts/release-files.mjs --verify stage
```

工具只核对本地文件，不验签、不测试安装、不创建标签或发布。每次发布都需维护者最终确认，确认后才创建草稿和标签。参见 [1.0.0 中英文说明](release-1.0.md)中的正式支持范围和试用风险。发布后把六个下载文件和 `SHA256SUMS` 放入同一空目录，运行 `node scripts/release-files.mjs --verify downloaded <已记录的清单摘要>`，同时再核验 APK 发布证书。遇到摘要不符按[回退演练](rollback-drill.md)处理。
