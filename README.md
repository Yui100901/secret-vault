# Secret Vault

一款离线个人密码本，集中管理账号、密码、密钥和两步验证码。所有数据保存在自己的设备上，无需注册服务账号，不提供云同步或多人共享。

**源码版本 v0.12.0** · [查看已发布的安装包](https://github.com/Yui100901/secret-vault/releases)。请先用虚构账号试用，保留原有密码库和恢复方式。本版本尚未经过独立安全审计。

**English interface** Select **English** on the setup or unlock screen, or use the language button in the vault toolbar. Your choice is saved on this device.

[安装与平台支持](#安装与平台支持) · [导入与迁移](#导入与迁移) · [安全说明](SECURITY.md) · [开发与验证](#开发与验证)

![Secret Vault 账号列表、收藏与动态验证码界面，使用虚构数据](docs/desktop.png)

## 安装与平台支持

在 [Releases](https://github.com/Yui100901/secret-vault/releases) 直接下载安装包和同版的 `SHA256SUMS`，核对 SHA-256 后安装。也可在对应 GitHub Actions 工作流中下载含单独校验文件的压缩包，保留 30 天。请按下表选择系统、架构和安装说明。

| 平台 | 目标环境 | 格式与签名 | 本地构建 |
| --- | --- | --- | --- |
| [Windows](#windows-安装) | Windows 10 22H2 / 11 x64 | 当前用户 NSIS 安装包，未签名 | `pnpm run build:windows` |
| [Android](docs/android.md) | Android 7.0 起，ARM64 | 临时测试签名 APK | `pnpm run build:android` |
| [Linux](docs/linux.md) | Ubuntu 24.04 x86_64 | 未签名的 DEB | `pnpm run build:linux` |
| [macOS](docs/macos.md) | macOS 12 起，Apple Silicon | DMG 和 APP 压缩包，临时签名，未经公证 | `pnpm run build:macos` |

**升级 Android 测试包前请先备份。** 每次构建使用独立临时签名，不能直接覆盖旧包。卸载会删除本地密码本，请先导出 `.pvault` 并在另一台设备验证能恢复。详见[Android 迁移说明](docs/android-native.md)。

## Windows 安装

目标平台为 Windows 10 22H2 和 Windows 11 的 x64 版本。安装范围为当前用户。运行应用无需安装 Node.js、Rust 或开发工具。安装包内含 WebView2 引导程序，电脑缺少 WebView2 时需要联网下载运行时，装好后可以离线使用密码本。

1. 登录 GitHub，打开 [Windows installer 工作流](https://github.com/Yui100901/secret-vault/actions/workflows/windows-installer.yml)，选择与目标分支和提交对应的成功构建。从 **Artifacts** 下载 `Secret-Vault-<版本>-windows-x64` 并解压。构建产物保留 30 天。
2. 在解压目录打开 PowerShell，运行下面的命令。确认输出的 SHA-256 与该次构建摘要及同目录的 `.sha256` 文件一致。**当前安装包未签名**，Windows 可能提示发布者未知。校验值只能用来核对文件，请确认构建来源。来源不明或校验不符时停止安装。
3. 双击 `Secret-Vault-<版本>-windows-x64-setup.exe`，按向导安装。默认程序目录为 `%LOCALAPPDATA%\Secret Vault`。从开始菜单打开 Secret Vault，创建主密码，退出后重新打开并解锁。

```powershell
Get-FileHash .\Secret-Vault-*-windows-x64-setup.exe -Algorithm SHA256
Get-Content .\Secret-Vault-*-windows-x64-setup.exe.sha256
```

### 升级、卸载与换机

- **升级**前先导出加密备份，退出应用，在同一 Windows 用户下运行新版安装包。完成后用原主密码解锁，核对账号、收藏顺序和动态码。安装包禁止降级。
- **卸载**时在 Windows 的「设置 → 应用」中找到 Secret Vault。默认保留密码本，重装后仍用原主密码解锁。勾选删除应用数据会一并清除本地密码本，请先确认备份可恢复。
- **换机**时将导出的 `.pvault` 文件带到新设备，创建并解锁新库，点「导入」并输入导出时设置的文件密码。核对记录后再处理旧设备上的数据。详见[导入与迁移](#导入与迁移)。

密码本和程序分开存放。数据库路径为 `%LOCALAPPDATA%\com.yui100901.secretvault\vault.sqlite3`。同一 Windows 用户运行开发版与安装版时会访问同一密码本，请勿同时打开两个版本。

## 日常使用

### 变更冲突

编辑、删除、改密和导出会核对打开操作窗口时的密码库版本。其他操作或另一个实例修改了库时，请锁定再重新解锁，核对最新内容后重试。导出只包含已确认的账号范围。

### 界面语言

默认使用简体中文。在创建或解锁页点「English」切换到英文，点「简体中文」切回来。进入密码本后也可在顶部工具栏切换，窄屏下只显示语言图标。切换立即生效，保留当前账号和搜索内容。语言资源可离线使用，偏好只记录在本机，不随密码库迁移。若系统禁用本地偏好存储，选择仅在当前会话内生效。

### 创建与解锁

首次打开时可输入两遍主密码建立本机密码本。选择「导入已有账号」会在建库后打开导入窗口。已有整库快照时可直接选择「从快照恢复整库」。以后每次进入只需解锁一次。建议使用足够长、独立的口令，并在安全的地方保管恢复资料。忘记主密码后，本地没有找回入口。

| 操作 | 需要的验证 |
| --- | --- |
| 搜索账号，查看网址、用户名、邮箱、电话与普通备注 | 解锁密码本 |
| 查看或复制当前 TOTP 动态码 | 解锁密码本 |
| 查看隐藏的敏感字段或直接复制隐藏值 | 重新输入主密码。已显示的内容可直接复制，复制不会延长时间 |
| 删除备用码、替换已有敏感值、删除账号、导出数据或修改主密码 | 重新输入主密码 |

- 一个账号可保存多个别名、网址、密钥和备用码。只有密钥的记录也可以保存。编辑时，留空的敏感字段会保留原值。可明确移除密码、TOTP、敏感备注或单条密钥，也可整组替换密钥或备用码。密码和密钥支持多行。
- 自定义字段默认敏感。普通字段在解锁后可直接查看和复制，敏感值不回填。更改已有敏感值、删除或转为普通字段需重验主密码。
- 「全部」和「收藏」分别记住手动顺序。点星标收藏后，可以单独调整常用账号的位置，也可以切换为按名称或最近更新排序。
- 单项显示 15 秒。「显示全部」只显示当前账号的密码、密钥、TOTP 种子、备用码及其他敏感字段，限时 120 秒。点击「立即隐藏」、切换账号、返回列表或窗口失焦都会结束授权。再次查看需要重新验证。闲置 5 分钟自动锁定。离开设备前可点右上角的「锁定」。
- Windows 监听系统会话切换、锁屏和睡眠通知。Linux 监听桌面屏保服务和 systemd-logind 的会话与睡眠通知。收到系统离开事件时立即撤销密码库会话，返回后须重新解锁。Linux 桌面服务缺失或未发送通知时，请在离开前手动锁定。Windows 10/11 和 Ubuntu 真实桌面的短时离开及唤醒仍待实测。
- 桌面端按 Ctrl+F 搜索、Ctrl+N 新增、Ctrl+L 锁定。Mac 使用 ⌘ 键。Android 返回键依次收起明文或对话框、返回列表、清除搜索并锁定。切至后台会锁定，正在使用系统文件选择器时有最多 90 秒的操作时间。

### 添加 TOTP

在「新增」或「编辑账号」中输入 Base32 密钥、粘贴完整的 `otpauth://totp/…` 链接，或点「从图片导入二维码」。核对服务商、账号、算法、位数和周期后保存。替换已保存的密钥需要再次输入主密码。

二维码在本机识别，支持 PNG 和 JPEG 图片或截图。图片限 8 MiB，单边最多 4096 像素，像素总数最多 8,388,608。含多个二维码时，请先裁剪到只剩目标码。识别后 5 分钟内保存，取消或锁定会丢弃识别结果。原图仍包含密钥，请妥善保管。

### 登录方式与备用码

- 使用 GitHub 登录 Hugging Face 时，在 Hugging Face 账号里添加登录方式，填写提供方 GitHub。点击「关联账号」即可搜索并直接选择对应账号，选中后可更换或解除关联。也可只填提供方。站点自己的邮箱、令牌和备用码保存在站点条目中。详情可双向跳转。删除提供方账号会解除关联，保留提供方名称和站点资料。
- 点网址可在系统浏览器打开 HTTP 或 HTTPS 地址，裸域名默认使用 HTTPS。旁边的复制按钮只复制原文。
- 查看备用码后可逐条复制。使用后在「编辑 → 管理备用码」删除对应行并验证保存，保存前可以撤销。可改用整组替换，每行一个。仅复制不会删码。

## 整库备份与恢复

- 在工具栏打开「整库备份与恢复」，选择「保存加密快照」，将 `.svault` 保存到应用以外的新文件。保管好**创建快照时的主密码**。更改当前密码后，旧快照依然可用旧密码恢复。
- 新设备可从首次使用页直接恢复。已有密码本时先解锁，验证当前主密码并另存一份旧库快照。只有备份写入成功并回读一致后，才能继续检查来源快照。
- 输入来源快照的主密码，选择文件并核对账号数量。确认后会替换整个密码本并锁定，重新解锁后请检查账号、关联、收藏和排序。需要回退时按相同步骤恢复旧库快照。合并账号请使用「导入账号」。
- [快照格式和兼容性](docs/snapshots.md) · Use **Backup and restore** for a whole-vault copy. Keep the original master password. Restoring replaces all accounts and locks the vault. Use **Import accounts** to merge instead.

## 导入与迁移

新版本可读取旧库和旧备份。有第三方登录信息时，JSON 和加密备份的内部数据使用 [v2](contracts/transfer-v2.schema.json)，请使用本版或更新版本恢复。无关联信息时仍导出 v1。单条导出不会额外导出提供方账号。导入时仅将同批成功导入的账号互相关联。如果未选提供方或在冲突预览中跳过了它，站点只保留提供方名称。如果迁移文件指定了关联 ID 却缺少对应账号，导入会拒绝整份文件。

在目标设备上先建库并解锁，再点「导入」选择文件。常见表头且没有冲突的文件可直接导入。其他 CSV 可按列位置指定字段，第一行视作表头。预览按逻辑记录列出无效行、重复项与冲突。冲突默认跳过，可逐条选择保留两份。确认时使用已读取并在内存中加密的副本，修改源文件后需取消并重新选择。已有账号保持不变。请核对导入数、跳过数和关键账号后再清理源文件。

| 格式 | 用途 | 保留的内容 |
| --- | --- | --- |
| 整库快照 `.svault` | 整体恢复，不参与账号合并 | 加密库头、全部记录和布局。使用生成快照时的主密码 |
| 加密迁移文件 `.pvault` | 推荐用于换机，可导出当前账号、勾选的账号或全部账号 | 完整记录、收藏和顺序。导出时另设文件密码，导入时输入该密码 |
| 明文 JSON | 完整迁移或自行检查数据 | 与加密迁移相同，包含原始密钥和备用码 |
| 明文 CSV | 与浏览器交换 | 导入常见 Chromium、Edge、Firefox 等表头，备注进入敏感区。导出仅包括同时有网址和密码的账号，保留名称、首个网址、用户名、密码和普通备注 |

请勿把明文文件放入同步目录、发到聊天中或提交到仓库。避免用电子表格打开 CSV。更改本机主密码不会改变已导出文件的密码。

## 开发与验证

使用 Tauri 2、React、TypeScript、Rust 和 SQLite。准备 Node.js 24、pnpm 11、稳定版 Rust 及 [Tauri 平台开发依赖](https://v2.tauri.app/start/prerequisites/)。Windows 需要 MSVC C++ 构建工具和 WebView2，Linux 需要 WebKitGTK 4.1 等开发库。

```sh
git clone https://github.com/Yui100901/secret-vault.git
cd secret-vault
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` 只启动前端。创建密码本、文件选择和剪贴板操作依赖 Tauri 原生进程。仅验证 Rust 核心时，无需安装前端或图形库。最后一条命令会同时检查前端并生成桌面调试程序，不创建安装包。

```sh
cargo test --locked -p vault-core -- --test-threads=2
cargo clippy --locked --all-targets -- -D warnings
pnpm run build:desktop:debug
```

核心逻辑在 `crates/vault-core`，原生窗口、文件和剪贴板适配在 `src-tauri`，界面在 `src`。仓库的测试样本和上图均使用虚构数据。

`pnpm run test:ui` 使用本机 Chrome 测试中英文切换、偏好持久化、窄屏、返回键、快捷键和锁定时序，也可以设置 `SV_CHROME` 指向 Chromium。此测试模拟原生调用。各平台安装测试使用单独的临时环境。跨平台迁移工作流只传递由公开测试样本生成的加密文件，在 Linux、macOS 和返回的 Linux 环境中分别建库，核对完整字段、收藏与排序。

界面文案集中在 [简体中文](src/i18n/zh-CN.ts) 和 [English](src/i18n/en.ts)。添加文案时同步更新两份资源，运行 `pnpm check` 检查翻译键与参数类型。账号名称、备注等用户数据保留原文。

### 候选验证与故障恢复

[版本与构建核对](docs/candidate.md) · [撤回演练与隔离恢复](docs/rollback-drill.md)

设备时间回拨或来源设备时间超前时，编辑与解除关联会保留记录的时间顺序。导出 JSON 或加密迁移文件时，旧记录中早于创建时间的更新时间会在导出副本中校正，原库保持不变。

### 构建 Windows 安装包

在 Windows x64 上按上述步骤安装开发依赖后运行 `pnpm run build:windows`。构建使用 MSVC 目标和锁定的依赖，首次构建需要联网获取打包工具。输出位于 `artifacts/windows/<版本>/`，包括 NSIS 安装包和 SHA-256 校验文件。发布新版本时同步更新 `package.json`、Tauri 配置、两份 Cargo 清单和对应锁文件，并递增 macOS 构建号。运行 `node scripts/check-build.mjs` 核对版本。四端 CI 在上传前分别核对本次文件清单和 SHA-256，并在任务摘要中记录提交、文件树、文件大小和签名模式。

正式签名需在受保护的独立环境中进行，默认 CI 仅生成测试包。操作及验证方法见 [Windows 与 Android](docs/signing-windows-android.md)、[Linux](docs/linux.md) 和 [macOS](docs/macos.md)。跨平台自动化在 Linux 与 macOS 间分别往返迁移 v1 文件和包含第三方登录关联的 v2 文件。Android 15 模拟器经系统文档选择器验证 v2 往返。最终安装包的真实设备双向迁移另行验收。

工作流进入默认分支后，可在 **Actions → Windows installer → Run workflow** 选择分支手动构建。工作流使用一次性 Windows 环境，以同一份源码生成的 `0.0.0` 作为升级测试基线。安装版测试覆盖建库、重启解锁、升级、卸载重装、敏感操作重验、TOTP、原生文件选择器与加密迁移。只有测试通过才上传当前版本，测试基线和测试密码本不随包分发。

## 接下来的工作

- 在 Windows 10 和 11 的全新系统上复核交互式安装、缺失 WebView2 时的流程与跨设备迁移。
- 补充备用码使用标记。
- 在不同厂商的 Android ARM64 手机上复核文件选择、锁屏、后台恢复和输入法适配。
