# Secret Vault 1.0.0 · 发布说明 / Release notes

2026-12-19 · [GitHub 正式版 / GitHub release](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) · [下载校验清单 / Download SHA256SUMS](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/SHA256SUMS) · [源码 / Source](https://github.com/Yui100901/secret-vault/commit/7a7d8953f36eaf1459f600865b61bc365d0e477d)

Secret Vault 将密码、密钥和动态验证码保存在本机。无需注册，没有云同步。[安装步骤](https://github.com/Yui100901/secret-vault/blob/main/README.zh-CN.md#下载与安装) · [使用手册](https://github.com/Yui100901/secret-vault/blob/main/docs/user-guide.md) · [安全说明](https://github.com/Yui100901/secret-vault/blob/main/SECURITY.md)

Secret Vault stores passwords, keys and one-time codes on your device. You can use it without signing up. There is no cloud sync. [Installation](https://github.com/Yui100901/secret-vault#download-and-install) · [User guide](https://github.com/Yui100901/secret-vault/blob/main/docs/user-guide.en.md) · [Security](https://github.com/Yui100901/secret-vault/blob/main/SECURITY.en.md)

**1.0 正式支持 Windows x64 和 Android ARM64。Linux 和 macOS 仅供试用，尚未经过大量测试，无法保证安装、兼容性或运行稳定性。请先使用虚构数据，并保留验证过的加密备份。**

**Windows x64 and Android ARM64 are officially supported. Linux and macOS builds are previews with limited testing. Installation, compatibility and reliable operation are not guaranteed. Start with sample data and keep a verified encrypted backup.**

### 选择安装文件 / Choose one download

| 系统 / Platform | 文件 / File | 使用说明 / Notes |
| --- | --- | --- |
| Windows 10 22H2 / 11 x64 | [`Secret-Vault-1.0.0-windows-x64-setup.exe`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-windows-x64-setup.exe) | 未签名安装版 / Unsigned installer |
| Windows 10 22H2 / 11 x64 | [`Secret-Vault-1.0.0-windows-x64-portable.zip`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-windows-x64-portable.zip) | 未签名免安装版，需 WebView2 / Unsigned portable app, WebView2 required |
| Android 10+ ARM64 | [`Secret-Vault-1.0.0-android-arm64-v8a.apk`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-android-arm64-v8a.apk) | 固定签名 / Signed with the Android release key |
| Linux · Ubuntu 24.04 amd64 | [`Secret-Vault-1.0.0-linux-amd64.deb`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-linux-amd64.deb) | 试用，未签名 / Preview, unsigned |
| macOS 12+ Apple Silicon | [`Secret-Vault-1.0.0-macos-arm64.dmg`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-macos-arm64.dmg) | 试用，临时签名，未经公证 / Preview, ad hoc, not notarized |
| macOS 12+ Apple Silicon | [`Secret-Vault-1.0.0-macos-arm64.app.zip`](https://github.com/Yui100901/secret-vault/releases/download/v1.0.0/Secret-Vault-1.0.0-macos-arm64.app.zip) | 试用，同一应用的压缩包 / Preview, ad hoc, not notarized |

### 1.0.0 文件核验 / Verify the 1.0.0 files

- `SHA256SUMS` SHA-256 `9db053f8ec68c589234a83efa90adf0e9881bd11cdc414e0c0126a8c41b92139`
- Android 版本号 / Android versionCode `1000003`
- Android 签名证书 / Android signing certificate SHA-256 `c5acc996edb7e32dc0c803fd37d46dde5ed23c9039c8a71f94687f7d11c9d6d8`
- macOS 构建号 / macOS build `21`

按完整文件名比对清单中的 SHA-256。Android 证书指纹用于检查签名身份，与 APK 文件摘要不同。

Match the SHA-256 digest to the exact filename in the manifest. Use the Android certificate fingerprint to check the signer separately from the APK file digest.

**测试范围**　本轮在已安装 WebView2 的 Windows 10 22H2 x64 标准账户和 Android 17 ARM64 真机上测试。Android 15 仅在 x86_64 模拟器上测试。Windows 11、全新 Windows 系统、缺少 WebView2 时的联网引导与断网提示，以及其他 Android 版本均未验证。Android 10 以下系统不在支持范围内。

**Test coverage** — We tested with a standard user account on Windows 10 22H2 x64 with WebView2 already installed and on an Android 17 ARM64 phone. Android 15 checks used an x86_64 emulator. We have not verified Windows 11, clean Windows installations or other Android versions. The online setup and offline prompts on systems without WebView2 also remain unverified. Versions below Android 10 are unsupported.

### 安装和升级

- Windows 和 Android 用户请使用最新正式版，不建议继续使用 0.x。若要迁出 0.x 的数据，请先在应用外保存加密备份，在隔离的密码本中验证恢复结果，再更换版本。
- 从本项目 Releases 下载所选文件和 `SHA256SUMS`，核对同名文件的 SHA-256。摘要不能证明发布者身份。来源或摘要异常时停止安装。本项目尚未经过独立安全审计。
- **Windows** 可能提示发布者未知。安装版可引导下载 WebView2，免安装版解压后运行 `secret-vault.exe`。同一 Windows 用户的两种版本共用 `%LOCALAPPDATA%\com.yui100901.secretvault\vault.sqlite3`。升级前备份并退出应用，切勿同时运行。ZIP 不包含个人数据。
- **Android** 升级前核对证书。相同包名、相同证书的旧版可按升级流程操作。临时签名测试版可能冲突，卸载会清空本机库。先在应用外保存 `.pvault` 并验证能在另一台设备恢复。指纹重试与锁定由手机系统管理，主密码不会重置系统计数。
- **Linux / macOS 试用版** 请先确认目标架构。macOS 可能拦截未经公证的应用，请保留系统安全设置。当前试用包使用主密码。
- **向浏览器迁移**时请保留原库并先试登录。Chrome 159 在 Windows 上按网站显示导入的账号，密码编辑框可能不显示 CSV 中的换行。发现差异请取消编辑。
- **恢复数据**时，选择性导入用 `.pvault` 和独立的备份密码，整库替换用 `.svault` 和创建快照时的主密码。不要公开明文 JSON、CSV 或绑定二维码。

### Install and upgrade

- On Windows and Android, upgrade from 0.x to the latest stable release. Before switching, save an encrypted backup outside the app and verify that you can restore it in a separate vault.
- Download one package and `SHA256SUMS` from this project's Releases page. Match the SHA-256 for the exact filename. A checksum alone cannot identify the publisher. Stop if the source or hash is unexpected. The project has not had an independent security audit.
- **Windows** may show an unknown publisher. The installer can download WebView2. For the portable build, extract the ZIP and run `secret-vault.exe`. Both builds use the same vault for your Windows user. Back up first and close the app before upgrading. The ZIP contains no personal data.
- **Android** requires the same app ID and signing certificate for an in-place upgrade. Uninstalling a test build deletes its data. Export an encrypted backup outside the app and verify it on another device first. Android controls biometric retries and lockouts. Your vault password cannot reset the phone's counter.
- **Linux and macOS previews** use a master password. Check your architecture. macOS may block the app. Keep system protections enabled.
- **Browser imports** may show the website in place of the account name. In Chrome 159 on Windows, the password editor may omit line breaks from a CSV password. Cancel edits if the value differs. Keep the original vault until you have tested sign-in.
- **Migration and recovery** use different passwords. Import a `.pvault` file with its separate backup password to merge accounts. Restoring a `.svault` snapshot replaces the vault and requires the original master password. Keep plaintext exports and setup codes private. Select **English** on the setup or unlock screen to switch languages.
