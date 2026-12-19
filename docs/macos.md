# 在 macOS 上使用 Secret Vault

当前提供 **Apple Silicon（arm64）测试包**。构建的最低系统版本设为 macOS 12.0。Intel 与 Universal 版本尚未构建，也未验证所有较早版本的 macOS。请先使用虚构账号试用。

## 下载与安装

**[1.0.0](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) 的 macOS 包仅供试用。** 尚未经过大量测试，可能存在安装、兼容或运行问题。请先用虚构账号验证并保留可恢复的备份。

1. 从 [Releases](https://github.com/Yui100901/secret-vault/releases) 下载 `Secret-Vault-<版本>-macos-arm64.dmg` 或 `Secret-Vault-<版本>-macos-arm64.app.zip`，以及同版 `SHA256SUMS`。
2. 在下载目录打开「终端」，运行 `shasum -a 256 Secret-Vault-*-macos-arm64.*`，对照同名文件核对摘要。来源不明或摘要不符时停止安装。
3. 打开 DMG，将 **Secret Vault** 拖到「应用程序」，推出磁盘映像后从 Finder 启动。也可选择解压 APP.ZIP，将其中的应用移到「应用程序」。只安装一个副本。
4. 初次使用时创建主密码。退出后再次打开，核对需输入主密码才能解锁。

开发测试可从 [macOS installer](https://github.com/Yui100901/secret-vault/actions/workflows/macos.yml) 下载对应提交的成功构建。解压后用 `shasum -a 256 -c Secret-Vault-*-macos-arm64.sha256` 核对其中两个文件。

**签名限制**　应用使用 ad hoc 临时签名，无 Developer ID 身份，未经 Apple 公证。下载的测试包可能因系统安全策略被拦截。校验文件和本地签名均不能确认开发者身份。请勿关闭系统安全功能。若设备策略要求经过公证的应用，请等待正式签名版本。

## Touch ID 与相机

所有密码本均须设置主密码。在支持 Touch ID、已录入指纹且应用具备数据保护钥匙串权限的 Mac 上，可在首次建库时勾选 Touch ID，或稍后进入安全设置启用。临时签名测试包没有这一授权，仍可使用主密码。指纹由 macOS 管理。

Touch ID 只用于解锁本机密码本。设置时先验证主密码，再实际读取一次受当前指纹集保护的随机凭据。凭据仅能解开日常访问所需的密钥，不随快照或迁移文件导出。查看原始密钥、导出和修改安全设置仍需主密码。取消系统提示不计为失败。连续三次验证失败或系统锁定生物识别后，改用主密码。录入指纹发生变化时，使用主密码解锁后关闭并重新启用 Touch ID。修改主密码或恢复整库后也需重新启用。

添加动态码时，选择扫描二维码才会请求相机权限。若系统 WebView 不支持相机、权限被拒或设备无摄像头，可以选择二维码图片、输入 Base32 密钥或粘贴完整的 TOTP 链接。

## 日常操作

| 操作 | 预期行为 |
| --- | --- |
| ⌘F / ⌘N / ⌘L | 搜索账号、新增账号、立即锁定密码本 |
| 查看动态码 | 解锁后直接可用。复制动态码无需再输入主密码 |
| 查看或复制敏感信息 | 隐藏时需验证主密码。单项显示 15 秒，显示全部仅限当前账号 120 秒。期间可直接复制，复制不续时。主窗口失焦默认立即隐藏明文，30 秒后锁定。可在[后台保护](user-guide.md#后台保护)调整 |
| 屏幕休眠、系统睡眠或切换用户 | 收到系统通知时撤销会话。系统唤醒后仍需重新解锁 |
| 系统锁屏 | 监听锁屏与解锁通知。各系统版本实际通知行为需真机复核，离开电脑前建议主动按 ⌘L |
| 关闭主窗口或按 ⌘Q | 退出应用。重新打开时已建立的密码本保持锁定 |

## 升级、移除与迁移

- 本地数据库为 `~/Library/Application Support/com.yui100901.secretvault/vault.sqlite3`。在 Finder 按 ⇧⌘G 可直接进入所在目录。
- 升级前导出加密备份，完全退出应用，再用新版替换原应用。重新启动后用原主密码解锁，确认关键账号、收藏顺序和动态码。
- 将 `Secret Vault.app` 移到废纸篓会保留密码本。清理软件可能会额外删除应用数据，请先在新设备上确认备份可恢复。
- 点击「导入」以系统对话框选择浏览器 CSV、JSON 或加密备份。换机时优先导出 `.pvault`，设置独立的备份密码。在目标设备建库并解锁，导入后复核记录。请勿将明文文件放入 iCloud 云盘。详见[迁移说明](user-guide.md#导入与迁移)。

## 构建与验证

在 Apple Silicon Mac 上准备 Xcode 命令行工具、原生 arm64 Rust 稳定版、Node.js 24 和 pnpm 11。在仓库根目录执行以下命令。

```sh
pnpm install --frozen-lockfile
pnpm run build:macos
```

输出位于 `artifacts/macos/<版本>/`。默认构建制作 ad hoc 测试包，无需提供证书、签名私钥或 Apple 账号凭据。

[打包工作流](../.github/workflows/macos.yml) 使用一次性 macOS 15 arm64 环境。它以同一份源码构建测试基线 0.0.0 和当前版本，校验签名、架构、应用标识、版本和图标，挂载 DMG 后将应用复制到用户的「应用程序」目录。测试使用 Launch Services 启动、正常退出、升级和再次启动，通过 Rust 测试程序在安装版实际使用的数据库中建库并复核虚构数据，最后移走应用并检查数据库摘要。此流程只允许在隔离的托管环境中运行。

仍需在目标 Mac 手动复核以下项目。请在 [#5](https://github.com/Yui100901/secret-vault/issues/5) 记录 macOS 版本、芯片和操作结果，不要上传密码本、明文密钥、剪贴板内容或账号截图。

- 从浏览器下载安装包，通过 Finder 首次启动，记录系统安全提示。CI 本地生成的包无法覆盖下载隔离提示。
- 用系统文件对话框导入虚构 CSV，在两台设备间往返导入加密备份，核对账号字段、收藏和排序。
- 验证错误口令不会显示或复制敏感内容。复制后用其他应用替换剪贴板内容，等待 30 秒，确认新内容仍在。
- 显示虚构密码后切换应用，确认默认立即隐藏，30 秒后锁定。关闭立即隐藏后，检查切回时单项密码仍受原 15 秒限制。分别关闭主窗口、锁屏或睡眠，确认重开或唤醒后需重新解锁。
- 在具有相应签名权限和 Touch ID 的 Mac 上验证开启、取消、失败计数、锁屏中断、指纹变化以及主密码回退。仅在隔离测试用户下调整系统指纹。验证扫码授权、拒绝、退出取景和相机释放。

## Developer ID 签名与公证

本节供以后具备发布身份和公证条件的稳定分发使用。1.0 的 macOS 试用包不具备这些条件。

稳定分发采用独立的签名步骤。公用测试工作流仅使用临时签名，使用测试包检查正式核验会拒绝临时身份，并模拟公证拒绝和提交失败。它不接触正式签名凭据。

### 维护者操作

1. 先在隔离构建环境测试应用，记录候选提交、文件树、构建链接和 APP.ZIP 的 SHA-256。在受保护的 Apple Silicon Mac 上核对同一提交，将已测试的 APP.ZIP 放在 `artifacts/macos/<版本>/`。签名过程直接使用这份归档。
2. 在登录钥匙串中准备 Developer ID Application 签名身份，通过 `security find-identity -v -p codesigning` 找到对应证书的 40 位身份标识。用 `xcrun notarytool store-credentials` 交互配置公证凭据。脚本只接收公开身份标识和钥匙串配置名称。不得提交、打印或打包私钥、证书文件、Apple 账号口令或 API 密钥。
3. 替换下方占位值，执行显式签名模式。工具会将签名后的应用归档和 DMG 分别提交给 Apple 公证服务。这一步需要联网。公证接受后把票据附到应用本身，再生成最终 APP.ZIP 和 DMG，最后为 DMG 签名、公证并附加票据。详见 [Apple 公证流程](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)。

如需提供 Touch ID，签名前将 `SV_MAC_PROFILE` 设为本机有效 Developer ID 描述文件的路径。描述文件须授权本团队的 `com.yui100901.secretvault`，签名脚本校验团队与应用标识后将其嵌入应用。脚本仅添加本应用标识、团队标识和相机权限，不申请共享钥匙串访问组。省略该变量时仅添加相机权限。Apple 的 [数据保护钥匙串说明](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains) 和 [相机权限说明](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.device.camera) 列出了平台要求。

```sh
export SV_MAC_TEAM_ID='<公开的 10 位 Team ID>'
SV_MAC_IDENTITY='<钥匙串中的证书身份标识>' \
SV_MAC_NOTARY_PROFILE='<钥匙串配置名称>' \
SV_MAC_ZIP_SHA256='<已审核的测试归档摘要>' \
bash scripts/macos/package.sh --release
```

发布前验证应用的 Apple Developer ID 身份、Team ID、代码标识、系统策略评估、公证票据、版本、架构与最终摘要。验证器分别从 DMG 和 APP.ZIP 取得应用，比较可执行文件，并将两个应用的版本和构建号分别与签收提交的配置核对。登记脚本输出的清单摘要 `SV_MAC_MANIFEST_SHA256`。任何一项失败均停止打包。通过后只从 `artifacts/macos-release/<版本>/` 分发 DMG、APP.ZIP 和摘要，已有同版目录时停止。将公开身份、构建记录、最终摘要及复测结论回填 [#21](https://github.com/Yui100901/secret-vault/issues/21)。

### 下载复核

从可信发布记录核对 Team ID、最终文件摘要和同名 `.sha256` 清单本身的 SHA-256。在另一个 Mac 上通过浏览器下载两个文件及同名 `.sha256` 清单，保留隔离标记。使用目标版本对应的已复核仓库副本及 Xcode 命令行工具，在仓库根目录运行下列命令。此流程不会启动应用或改动已有密码本。

```sh
SV_MAC_TEAM_ID='<可信的 Team ID>' \
SV_MAC_MANIFEST_SHA256='<已核准清单的 64 位小写十六进制摘要>' \
bash scripts/macos/verify-release.sh "$HOME/Downloads" '<版本>'
```

隔离的托管安装任务在准备好 0.0.0 临时签名基线及正式包后，可设置 `SV_MAC_TEAM_ID` 并运行 `bash scripts/macos/smoke.sh --release`，分别验证测试基线和正式安装身份。最后仍须在 Apple Silicon 真机上通过 Finder 安装并首次打开应用，记录 Gatekeeper 提示和系统版本，按 [#5](https://github.com/Yui100901/secret-vault/issues/5) 完成升级、恢复与跨端实测。请勿删除隔离标记或绕过系统策略。
