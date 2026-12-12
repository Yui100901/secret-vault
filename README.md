# Secret Vault

一款离线个人密码本，集中管理账号、密码、密钥和两步验证码。所有数据保存在自己的设备上，无需注册服务账号，不提供云同步或多人共享。

**v0.1.0-alpha.1 正在开发。** 当前以桌面端为主，移动端尚未完成原生适配。请先用虚构账号试用，保留原有密码库和恢复方式。本版本尚未经过独立安全审计。

[首版源码](https://github.com/Yui100901/secret-vault/tree/feat/first-local-vault) · [安全说明](SECURITY.md) · [开发与验证](#开发与验证)

![Secret Vault 账号列表、收藏与动态验证码界面，使用虚构数据](docs/desktop.png)

## 日常使用

首次打开时输入两遍主密码建立本机密码本。以后每次进入只需解锁一次。建议使用足够长、独立的口令，并在安全的地方保管恢复资料。忘记主密码后，本地没有找回入口。

| 操作 | 需要的验证 |
| --- | --- |
| 搜索账号，查看网址、用户名、邮箱、电话与普通备注 | 解锁密码本 |
| 查看或复制当前 TOTP 动态码 | 解锁密码本 |
| 查看或复制密码、应用密钥、TOTP 原始密钥、备用码或敏感备注 | 每次重新输入主密码 |
| 替换已有敏感值、删除账号、导出数据或修改主密码 | 重新输入主密码 |

- 一个账号可保存多个别名、网址、密钥和备用码。只有密钥的记录也可以保存。编辑时，留空的敏感字段会保留原值，填入新密钥列表或备用码列表会替换原来的整组内容。
- 「全部」和「收藏」分别记住手动顺序。点星标收藏后，可以单独调整常用账号的位置，也可以切换为按名称或最近更新排序。
- 敏感明文显示 15 秒后隐藏，窗口失焦时提前隐藏。闲置 5 分钟自动锁定。离开设备前可点右上角的「锁定」。

## 导入与迁移

在目标设备上先建库并解锁，再点「导入」选择文件。文件在本机解析，遇到与库中已有账号冲突的记录会跳过，不会覆盖原数据。请核对导入数、跳过数和关键账号后再清理源文件。

| 格式 | 用途 | 保留的内容 |
| --- | --- | --- |
| 加密迁移文件 `.pvault` | 推荐用于换机，可导出当前账号或全部账号 | 完整记录、收藏和顺序。导出时另设文件密码，导入时输入该密码 |
| 明文 JSON | 完整迁移或自行检查数据 | 与加密迁移相同，包含原始密钥和备用码 |
| 明文 CSV | 与浏览器交换 | 导入常见 Chromium、Edge、Firefox 等表头，备注进入敏感区。导出仅包括同时有网址和密码的账号，保留名称、首个网址、用户名、密码和普通备注 |

请勿把明文文件放入同步目录、发到聊天中或提交到仓库。避免用电子表格打开 CSV。更改本机主密码不会改变已导出文件的密码。

## 开发与验证

使用 Tauri 2、React、TypeScript、Rust 和 SQLite。准备 Node.js 24、pnpm 11、稳定版 Rust 及 [Tauri 平台开发依赖](https://v2.tauri.app/start/prerequisites/)。Windows 需要 MSVC C++ 构建工具和 WebView2，Linux 需要 WebKitGTK 4.1 等开发库。

```sh
git clone -b feat/first-local-vault https://github.com/Yui100901/secret-vault.git
cd secret-vault
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` 只启动前端。创建密码本、文件选择和剪贴板操作依赖 Tauri 原生进程。仅验证 Rust 核心时，无需安装前端或图形库。

```sh
cargo test --locked -p vault-core -- --test-threads=2
cargo clippy --locked --all-targets -- -D warnings
pnpm build
cargo check --locked --manifest-path src-tauri/Cargo.toml
```

核心逻辑在 `crates/vault-core`，原生窗口、文件和剪贴板适配在 `src-tauri`，界面在 `src`。仓库的测试样本和上图均使用虚构数据。

## 接下来的工作

- 在 Windows 上验证安装、重启、剪贴板清理与跨设备迁移。
- 补充导入冲突预览、密钥逐项删除和备用码使用标记。
- 接入 Android 系统文件选择器，验证应用切到后台、锁屏与恢复时的行为。
