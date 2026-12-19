# Secret Vault

[English](README.md) · 简体中文

离线个人密码本，用于管理账号、密码、密钥和动态验证码。数据保存在本机，无需注册，不提供云同步。

切换应用时默认立即隐藏明文，30 秒后锁定密码本。可在[后台保护](docs/user-guide.md#后台保护)中分别调整这两项。

[下载最新正式版](https://github.com/Yui100901/secret-vault/releases/latest) · [用户使用手册](docs/user-guide.md) · [安全说明](SECURITY.md) · [开发与验证](#开发与验证)

## 下载与安装

**[Secret Vault 1.0.0](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) 正式支持 Windows x64 和 Android ARM64。** 建议 0.x 用户升级到最新正式版。已有数据的用户请先按[迁移说明](docs/user-guide.md#导入与迁移)备份并验证能恢复。

按系统和处理器选择一个安装文件，同时下载同一版本的 `SHA256SUMS`。详见 [1.0.0 文件清单和签名说明](docs/release-1.0.md)。

| 平台及目标环境 | 选择一个文件 | 签名与支持范围 |
| --- | --- | --- |
| [Windows 10 22H2 / 11 x64](#windows-安装) | `-windows-x64-setup.exe` 或 `-windows-x64-portable.zip` | 两种均未签名，正式支持 |
| [Android 10 及以上，ARM64](docs/android.md) | `-android-arm64-v8a.apk` | 固定发布证书，正式支持 |
| [Ubuntu 24.04，amd64](docs/linux.md) | `-linux-amd64.deb` | 未签名，试用 |
| [macOS 12 及以上，Apple Silicon](docs/macos.md) | `-macos-arm64.dmg` 或 `-macos-arm64.app.zip` | 临时签名，未经公证，试用 |

**测试范围**　本轮在已安装 WebView2 的 Windows 10 22H2 x64 标准账户和 Android 17 ARM64 真机上测试。Android 15 仅在 x86_64 模拟器上测试。Windows 11、全新 Windows 系统、缺少 WebView2 时的联网引导与断网提示，以及其他 Android 版本均未验证。

**Linux 和 macOS 可以试用，尚未经过大量测试，可能存在安装、兼容或运行问题。** 请先用虚构数据验证。项目尚未经过独立安全审计。升级、换包或卸载前，先在应用外保存[可恢复的加密备份](docs/user-guide.md#整库备份与恢复)。

在下载目录计算所选文件的 SHA-256，逐位对照 `SHA256SUMS` 中**相同文件名**的一行。摘要能检查文件是否一致，不能证明发布者身份。来源不明或摘要不符时请停止安装。

```powershell
# Windows PowerShell
Get-FileHash .\Secret-Vault-* -Algorithm SHA256
Get-Content .\SHA256SUMS
```

Linux 使用 `sha256sum Secret-Vault-*`，macOS 使用 `shasum -a 256 Secret-Vault-*`。Android 可在电脑上核对后再传到手机。GitHub Actions 的测试产物另附 `.sha256`，其中 `-test.apk` 使用临时签名，不能作为固定签名版的升级包。

## Windows 安装

两种版本都使用 WebView2。系统可能提示发布者未知。

- **安装版**双击 EXE，按向导为当前用户安装，默认目录为 `%LOCALAPPDATA%\Secret Vault`。缺少 WebView2 时，引导程序需联网下载运行时。安装后从开始菜单启动。
- **免安装版**在已有 WebView2 的电脑上将 ZIP 完整解压到独立文件夹，运行 `secret-vault.exe`。升级时退出应用并解压到新目录。请勿在压缩包内直接运行。

同一 Windows 用户的安装版、免安装版和桌面开发版共用 `%LOCALAPPDATA%\com.yui100901.secretvault\vault.sqlite3`。请勿同时运行。复制或删除程序目录不会带走或清除密码本。

升级安装版时，退出应用，以原 Windows 用户运行新版 EXE。安装程序禁止降级。升级后用原主密码解锁并核对数据。

卸载默认保留密码本。**勾选删除应用数据并确认后，安装版和免安装版共用的本地密码本会被永久删除。** 选择「否」会退出卸载，保留程序和密码本。删除前请先在应用外保存并验证加密备份。

## 其他平台安装

- **Android** 需要可用的 Android System WebView。用系统安装器打开 APK。只有包名和证书一致、版本符合要求才能正常覆盖升级。签名冲突时先按[换包步骤](docs/android.md#安装与升级)验证迁移，卸载或清除数据会删除本机密码本。
- **Linux** 在下载目录用 `sudo apt install ./Secret-Vault-*-linux-amd64.deb` 安装单个目标包，详见 [Linux 安装](docs/linux.md)。
- **macOS** 打开 DMG 或解压 APP.ZIP，把应用移到「应用程序」。系统可能阻止未公证的应用。请保留系统安全设置，详见 [macOS 安装](docs/macos.md)。

## 开发与验证

项目使用 Tauri 2、React、TypeScript、Rust 和 SQLite。准备 Node.js 24、`package.json` 指定的 pnpm 11、稳定版 Rust 及 [Tauri 平台开发依赖](https://v2.tauri.app/start/prerequisites/)。Windows 使用 MSVC C++ 构建工具和 WebView2。请在独立测试用户下使用虚构数据。

```sh
git clone https://github.com/Yui100901/secret-vault.git
cd secret-vault
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` 只启动前端。建库、文件选择和剪贴板操作依赖原生进程。界面及[中英文文案](src/i18n)位于 `src`，平台适配位于 `src-tauri`，密码本核心位于 `crates/vault-core`。

应用直接打包[中文手册](docs/user-guide.md)和[英文手册](docs/user-guide.en.md)，供离线阅读。操作说明变化时请同步更新两份文件。每个二级标题对应一章，正文使用段落、列表、表格和章内跳转链接，方便在 GitHub 和应用中查看。

```sh
pnpm check
pnpm run test:ui
cargo test --locked -p vault-core -- --test-threads=2
cargo clippy --locked --all-targets -- -D warnings
node scripts/check-build.mjs
pnpm run build:desktop:debug
```

界面测试模拟原生调用，使用 Chrome 或 `SV_CHROME` 指向的 Chromium。桌面调试构建不创建安装包。在目标平台上按下表构建。

| 平台 | 命令 | 额外要求与产物 |
| --- | --- | --- |
| Windows x64 | `pnpm run build:windows` | 默认路径的 7-Zip，生成 EXE 和 ZIP |
| [Android](docs/android.md) | `pnpm run build:android` | JDK、SDK 和 NDK，生成测试 APK |
| [Linux](docs/linux.md) | `pnpm run build:linux` | WebKitGTK 4.1 等依赖，生成 DEB |
| [macOS](docs/macos.md) | `pnpm run build:macos` | Apple Silicon，生成 DMG 和 APP.ZIP |

[候选版本与构建核对](docs/candidate.md) · [Windows 分发与 Android 签名](docs/signing-windows-android.md) · [回退演练](docs/rollback-drill.md)
