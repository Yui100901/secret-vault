# Secret Vault 1.0 发布说明模板

> 此页是分发计划，尚未发布。最终确认前不创建标签或 Release。发布时将下方正文与核验记录一起使用，只填写最终文件的实测结果、提交、证书指纹及清单摘要。

## Secret Vault 1.0.0

Secret Vault 将密码、密钥和动态验证码保存在本机。无需注册，没有云同步。[安装步骤](https://github.com/Yui100901/secret-vault#下载与安装) · [使用手册](https://github.com/Yui100901/secret-vault/blob/main/docs/user-guide.md) · [安全说明](https://github.com/Yui100901/secret-vault/blob/main/SECURITY.md)

**Windows 和 Android 是本次重点验收平台。Linux 和 macOS 提供试用包，可以试用，尚未经过大量测试，可能存在安装、兼容或运行问题，无法保证没有问题。请先使用虚构数据，并保留验证过的加密备份。**

**Windows and Android are the primary platforms. Linux and macOS builds are available to try with limited testing. Installation, compatibility or runtime issues may occur. Start with sample data and keep a verified encrypted backup.**

### 选择安装文件 / Choose one download

| 系统 / Platform | 文件 / File | 使用说明 / Notes |
| --- | --- | --- |
| Windows 10 22H2 / 11 x64 | `Secret-Vault-1.0.0-windows-x64-setup.exe` | 未签名安装版 / Unsigned installer |
| Windows x64 | `Secret-Vault-1.0.0-windows-x64-portable.zip` | 未签名免安装版 / Unsigned portable app, WebView2 required |
| Android 7.0+ ARM64 | `Secret-Vault-1.0.0-android-arm64-v8a.apk` | 固定签名 / Signed with the Android release key |
| Ubuntu 24.04 amd64 | `Secret-Vault-1.0.0-linux-amd64.deb` | 试用，未签名 / Preview, unsigned |
| macOS 12+ Apple Silicon | `Secret-Vault-1.0.0-macos-arm64.dmg` | 试用，临时签名，未经公证 / Preview, ad hoc, not notarized |
| macOS 12+ Apple Silicon | `Secret-Vault-1.0.0-macos-arm64.app.zip` | 试用，同一应用的压缩包 / Preview, ad hoc, not notarized |

### 安装和升级

- 从本项目 Releases 下载所选文件和 `SHA256SUMS`，核对同名文件的 SHA-256。摘要不能证明发布者身份。来源或摘要异常时停止安装。本项目尚未经过独立安全审计。
- **Windows** 可能提示发布者未知。安装版可引导下载 WebView2，免安装版解压后运行 `secret-vault.exe`。同一 Windows 用户的两种版本共用 `%LOCALAPPDATA%\com.yui100901.secretvault\vault.sqlite3`。升级前备份并退出应用，切勿同时运行。ZIP 不包含个人数据。
- **Android** 升级前核对证书。相同包名、相同证书的旧版可按升级流程操作。临时签名测试版可能冲突，卸载会清空本机库。先在应用外保存 `.pvault` 并验证能在另一台设备恢复。指纹重试与锁定由手机系统管理，主密码不会重置系统计数。
- **Linux / macOS 试用版** 请先确认目标架构。macOS 可能拦截未经公证的应用，请保留系统安全设置。当前试用包使用主密码。
- **恢复数据**时，选择性导入用 `.pvault` 和独立的备份密码，整库替换用 `.svault` 和创建快照时的主密码。不要公开明文 JSON、CSV 或绑定二维码。

### Install and upgrade

- Download one package and `SHA256SUMS` from this project's Releases page. Match the SHA-256 for the exact filename. A checksum alone cannot identify the publisher. Stop if the source or hash is unexpected. The project has not had an independent security audit.
- **Windows** may show an unknown publisher. The installer can download WebView2. For the portable build, extract the ZIP and run `secret-vault.exe`. Both builds use the same vault for your Windows user. Back up first and close the app before upgrading. The ZIP contains no personal data.
- **Android** requires the same app ID and signing certificate for an in-place upgrade. Uninstalling a test build deletes its data. Export an encrypted backup outside the app and verify it on another device first. Android controls biometric retries and lockouts. Your vault password cannot reset the phone's counter.
- **Linux and macOS previews** use a master password. Check your architecture. macOS may block the app. Keep system protections enabled.
- **Migration and recovery** use different passwords. Import a `.pvault` file with its separate backup password to merge accounts. Restoring a `.svault` snapshot replaces the vault and requires the original master password. Keep plaintext exports and setup codes private. Select **English** on the setup or unlock screen to switch languages.
