# Windows 分发校验与 Android 候选包签名

Windows x64 从 1.0 起同时发布未签名的 NSIS 安装包与 ZIP 免安装版。Android ARM64 正式版本使用固定签名。普通 PR 构建无权访问正式签名身份，生成的临时签名 APK 只用于测试。核对最终文件后按[四端分发步骤](candidate.md#10-分发核对)合并清单，保留每个文件对应的验收记录。

## Android 正式签名前

1. 从已复核的候选提交无密钥构建。记录提交、文件树、运行链接、应用版本和待签原件的 SHA-256。单独复核来源与摘要，避免直接信任待签文件附带的清单。
2. 在独立、受保护的发布环境使用同一提交的签名脚本。只有审批后才能访问签名密钥。不要在签名环境中安装依赖或执行构建。禁止输出环境变量、启用命令跟踪或缓存工作目录。
3. 给签名步骤单独注入 `SV_SIGNING_APPROVED=yes` 和已核准的 `SV_UNSIGNED_SHA256`。摘要与证书指纹均为 64 位十六进制，无分隔符。若使用 GitHub Actions，只允许本仓库 main 的手动任务，另需在仓库外配置受保护环境及审批。变量只表示本次签名意图，不能代替权限隔离。
4. 输出目录已有同版本时停止。只分发最终签名文件与重算的校验清单。记录公开的发布者或证书指纹、最终摘要、设备与实测结论。使用者需从可信渠道另行核对证书身份。

## Windows x64

从 1.0 起每次发布均提供 `Secret-Vault-<版本>-windows-x64-setup.exe` 和 `Secret-Vault-<版本>-windows-x64-portable.zip`。二者均未签名，Windows 可能显示未知发布者。请从项目官方 Releases 页面下载。SHA-256 可以核对文件内容，不能代替发布者身份验证。

1. 用 `pnpm run build:windows --with-baseline` 构建。标准用户任务核对安装、升级、卸载和重装，从 ZIP 解压唯一的主程序，比较安装后主程序的摘要，验证免安装方式能打开同一用户的库。测试基线不发布。
2. 在可信的对应提交检查构建记录和两份文件的 SHA-256。用 PowerShell 7 在签收时、从草稿下载后、从公开 Release 下载后各执行一次下面的命令。两个参数来自已核准的构建记录，不能临时从下载目录计算后传入。
3. 发布说明列明未签名状态、WebView2 依赖、用户数据位置和升级步骤，参见[Windows 安装](../README.zh-CN.md#windows-安装)。

```powershell
./scripts/windows/verify-unsigned.ps1 -Directory <下载目录> -InstallerSha256 <EXE摘要> -PortableSha256 <ZIP摘要>
```

### 备用的 Authenticode 验证工具

以下工具只供单独的签名实验。当前 Windows 正式发行流程使用上面的双包检查，保留备用工具原有的签名校验要求。

- 无密钥构建使用 `pnpm run build:windows --with-baseline`。将 `artifacts/windows/<版本>/*-setup.exe` 按原路径送到签名环境，保留测试用的 `baseline.exe` 在无密钥环境。
- 发布账户在 `Cert:\CurrentUser\My` 中使用受保护的代码签名证书。指定完整的 `SV_WINDOWS_PUBLISHER` 证书 Subject、`SV_WINDOWS_CERT_SHA256` 和可信 RFC 3161 时间戳服务 `SV_WINDOWS_TIMESTAMP`。使用已安装 Windows SDK 的签名工具，在 PowerShell 7 执行 `./scripts/windows/sign.ps1`。输出位于 `artifacts/stable/windows/<版本>/`。
- 在另一台一次性 GitHub 托管 Windows 运行器上按原路径放回最终 EXE 与摘要。按 Windows 安装包工作流准备基线、依赖和 `SV_TEST_RUNNER`，传入公开 Subject、证书指纹和签署完成后核准的安装包摘要 `SV_WINDOWS_SHA256`，执行 `./scripts/windows/test-user.ps1 -Stable`，覆盖普通用户安装、升级、启动、卸载及重装。历史升级记录见 [#51](https://github.com/Yui100901/secret-vault/issues/51)，按[变更范围](candidate.md#兼容性与设备验证)决定是否复测。
- 下载后，在目标提交检出目录下设置同样的 `SV_WINDOWS_PUBLISHER`、`SV_WINDOWS_CERT_SHA256` 及 `SV_WINDOWS_SHA256`，从可信记录取得这三项。使用 PowerShell 7 执行 `./scripts/windows/verify-release.ps1 -Path <下载的安装包路径>`。脚本核对版本文件名、实际摘要、Authenticode 身份与时间戳，不启动安装程序。
- 如需人工复核，执行 `Get-FileHash .\*.exe -Algorithm SHA256`。使用 `Get-AuthenticodeSignature .\*.exe | Format-List Status,SignerCertificate,TimeStamperCertificate` 查看签名，确认状态为 Valid，发布者和安装确认框符合预期。用 `(Get-AuthenticodeSignature .\*.exe).SignerCertificate.GetCertHashString('SHA256')` 核对指纹。

## Android ARM64

- 无密钥构建使用 `pnpm run build:android`。保留控制台记录的 `*-release-unsigned.apk` 及其摘要，临时签名的 `*-test.apk` 只用于测试。
- 本仓库分支的 PR 或 main 手动构建会单独保留 `android-arm64-unsigned-<构建提交>` 7 天。只接受已复核且合入 main 的同一文件树。核对工作流的提交、文件树和附件归档摘要，解压后确认只有 `arm64-release-unsigned.apk`，再将该文件的 SHA-256 与构建日志中 `Unsigned APK for separate review` 的记录逐字比对。归档摘要、未签名原件摘要、测试包摘要和最终包摘要各不相同。不要安装或发布未签名原件。
- 签名机使用 JDK 21、Android Build Tools 36.0.0，设置 `JAVA_HOME` 和 `ANDROID_HOME` 绝对路径。密钥库必须位于检出目录外，由密钥管理系统限制访问。签名步骤注入 `SV_ANDROID_KEYSTORE` 绝对路径、`SV_ANDROID_ALIAS`、`SV_ANDROID_STORE_PASSWORD` 和 `SV_ANDROID_KEY_PASSWORD`。不要通过命令行传入口令。
- 设置已核准的 `SV_ANDROID_CERT_SHA256` 和上一个同证书构建的 `SV_ANDROID_PREVIOUS_VERSION_CODE`。首次采用该证书时填 0，此后从受保护的发布记录读取并在签名成功后更新。执行 `node scripts/android/sign.mjs <路径>/<名称>-release-unsigned.apk`。输出位于 `artifacts/stable/android/<版本>/`。
- 用加密离线副本备份正式密钥库，独立保管恢复凭据。在另一台受控机器恢复副本，以同一公开指纹签署下一候选包并复验。恢复失败或指纹变化时暂停发布。
- 在无密钥的同版本检出中，保留 JDK、SDK、公开证书指纹与本次升级前的版本码。从可信记录设置签署完成后核准的 APK 摘要 `SV_ANDROID_SHA256`。执行 `node scripts/android/sign.mjs --verify <下载的文件.apk>`，核对输出摘要。
- 如有上一份同证书版本，额外从历史发布记录设置 `SV_ANDROID_PREVIOUS_VERSION`（不含 v 前缀）、`SV_ANDROID_PREVIOUS_SHA256` 及对应的 `SV_ANDROID_PREVIOUS_VERSION_CODE`。执行 `node scripts/android/sign.mjs --verify-upgrade <旧版.apk> <新版.apk>`。两份实际文件均须通过摘要、证书、应用 ID、版本、架构及权限检查，新包的 versionCode 必须更大。签名验证使用本地 SDK，无需传入密钥。
- 在 ARM64 真机安装上一签名版本，创建虚构库，再用新包直接升级。核对原主密码、账号、密钥、收藏和全部账号顺序、关联及备用码，见 #3。两次真实构建与真机结果均需记录。
