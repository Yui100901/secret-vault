# 账号迁移与整库恢复回归

在干净检出中使用虚构数据。测试会在临时目录创建数据库，独立的故障测试进程会在事务提交前退出。不要把真实密码库放入测试目录。

```sh
cargo test --locked -p vault-core --test migration -- --test-threads=2
cargo test --locked -p vault-core --test recovery
cargo test --locked -p vault-core --lib sqlite_full_rolls_back_import_and_replacement
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib selected_plaintext_only_reaches_the_confirmed_destination
```

最后一条使用桌面端原生测试环境。完整核心回归请执行 `cargo test --locked -p vault-core -- --test-threads=2`，其中还含历史迁移文件和 v1 兼容测试。

## CSV 分类基准

样本来自 [CSV 测试目录](../crates/vault-core/tests/fixtures/csv)，顺序导入并默认跳过冲突。v0.2.0 的数据取自 [旧版浏览器导入测试](https://github.com/Yui100901/secret-vault/blob/bc51f2143c4ecbbdf6eebb13a493acac533a6c79/crates/vault-core/tests/flows.rs)。新版本通过预览接口逐行对照 [分类清单](../crates/vault-core/tests/fixtures/csv-expected.json)。

| 样本 | v0.2.0 新增／跳过 | 新增 | 批内重复 | 冲突 | 无效 | 待映射 |
|---|---|---:|---:|---:|---:|---:|
| 01 Chromium | 3／3 | 3 | 1 | 1 | 1 | 0 |
| 02 Edge | 2／1 | 2 | 0 | 1 | 0 | 0 |
| 03 Firefox | 1／1 | 1 | 0 | 1 | 0 | 0 |
| 04 别名 | 2／0 | 2 | 0 | 0 | 0 | 0 |
| 05 自定义表头 | 拒绝 | 0 | 0 | 0 | 0 | 1 |
| 合计 | 8／5，另有 1 条拒绝 | 8 | 1 | 3 | 1 | 1 |

05 在单独的空库确认中文列映射。原库补录 TOTP、备用码和收藏后，重导前四份文件，数据库版本保持不变。重启后比较所有字段及两套布局。

## 验收边界

| 工单 | 自动化检查 | 候选版补测 |
|---|---|---|
| #50 | 14 条逻辑记录、按行分类、映射确认与重复导入 | Ubuntu 安装版的 X11 和 Wayland 任务通过 GTK 选择器分别核对每行分类、映射、取消与补录后重导。其他平台仍待复核 |
| #52 | 中英界面验证筛选、计数、零条禁用和更改范围后复验。核心验证所选三条中仅一条写出，保留五列 | 使用 pass-import 3.5 的 Chrome CSV 导入器在临时目录读回 1 条，五个字段逐项相同。目标浏览器自身的界面仍待验证 |
| #55、#61 | 同名提供方、仅站点、跨口令、v2 子集、空库和非空库、关联重建、重排后的同 ID 冲突 | 安装包的双向导航、解除关联与跨端往返 |
| #64 | 损坏文件、超限、异常引用、过期预览、并发写入、事务内锁库、重试 | 系统选择器取消与迟到结果、实际存储空间不足 |
| #66 | 新旧快照及迁移口令、改密、整库替换和中断后重启。Linux 安装测试在临时用户下另测原生快照、错误口令、取消与替换后的备用码状态 | 目标平台的备份写入失败、原生恢复、断电或等效设备故障 |
| #62 | 检查 SQLite、回滚日志、加密快照、加密迁移、公开状态、子进程输出和锁定后的 Chromium 存储。桌面端另测 CSV 和 JSON 写出中断 | 系统日志、崩溃报告、WebView 存储、选择器缓存、任务预览和跨应用剪贴板 |

SQLite 容量测试只限制测试连接的可用页数。中断测试在导入、替换及改密的回滚日志出现后退出子进程，再由独立连接用原口令检查全部账号与布局。实际存储设备故障和系统级数据残留仍需逐平台取证。

回填时只记录候选提交、运行链接、平台、故障点、脱敏比对结果和待验项。不要上传测试目录、口令、导出文件或未脱敏截图。
