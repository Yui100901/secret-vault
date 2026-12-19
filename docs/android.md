# Android 安装与构建

[English](android.en.md) · 简体中文 · [用户使用手册](user-guide.md)

1.0 面向 **Android 10 及以上的 ARM64 手机**，需要较新的 Android System WebView。应用标识为 `com.yui100901.secretvault`。

本轮在 Android 17 ARM64 真机上测试，Android 15 仅在 x86_64 模拟器上测试，其他系统版本未验证。APK 仍保留 `minSdk 24` 的安装门槛。即使能安装，Android 10 以下系统也不在支持范围内。x86_64 版仅供模拟器验证。

## 安装与升级

### 固定签名版

1. 从[最新正式版](https://github.com/Yui100901/secret-vault/releases/latest)下载固定签名的 `Secret-Vault-<版本>-android-arm64-v8a.apk` 和同版 `SHA256SUMS`。[1.0.0 签名信息](release-1.0.md)列出了证书指纹和构建号。不要把带 `-test` 的包当作升级包。
2. 按 [SHA-256 核对步骤](../README.zh-CN.md#下载与安装)检查 APK。有 Android Build Tools 时可运行 `apksigner verify --verbose --print-certs 文件名.apk`，与可信来源的发布证书 SHA-256 指纹核对。文件摘要和证书指纹是两个不同的值。
3. 升级前将加密备份保存在应用外并验证可恢复。用系统安装器打开 APK，核对应用和来源。包名、证书一致且新版构建号递增时才按覆盖升级流程操作。升级后用原主密码解锁，核对账号、动态码和排序。
4. 若安装器提示冲突，先保留旧应用。**卸载或清除数据会删除本机密码本。** 从旧包导出 `.pvault`，在另一台可信设备导入并确认资料完整，之后才能考虑更换签名并迁回。详见[换机步骤](user-guide.md#导入与迁移)。

### Actions 临时签名测试版

1. 登录 GitHub，从 [Android test APK 工作流](https://github.com/Yui100901/secret-vault/actions/workflows/android.yml) 对应提交的成功构建中下载 ARM64 产物。解压得到 `Secret-Vault-<版本>-android-arm64-v8a-test.apk` 和同名 `.sha256` 文件。
2. 在解压目录运行 `sha256sum -c *.apk.sha256`。Windows 可用 `Get-FileHash .\*.apk -Algorithm SHA256`，核对文件摘要和 GitHub 构建摘要。来源或摘要不符时停止安装。
3. 将 APK 传到手机，用系统安装器打开，确认安装来源和应用名称。使用虚构账号试用，首次启动时创建主密码。系统支持时可选用强生物识别，稍后也可从「设置 → 安全与解锁」管理。

**Actions 每次构建的测试签名会变化。** 临时私钥在本次构建后删除。测试包之间或换到固定签名包时不能依赖覆盖升级，请按上面的换包步骤操作。

本地文件位于应用私有目录的 `no_backup/vault.sqlite3`。Release APK 不申请网络或全盘访问权限。相机仅在主动扫码时申请，拒绝后仍可手动输入或使用图片。系统自动备份和设备间复制均已禁用。请按[文件迁移与真机复核说明](android-native.md)操作。

## 从源码构建

准备 Node.js 24、pnpm 11.25.0、Rust 稳定版、JDK 21 和 [Android SDK 命令行工具](https://developer.android.com/tools)。设置 `ANDROID_HOME` 与 `JAVA_HOME`，将 SDK 命令行工具和 JDK 的 `bin` 目录加入 PATH。以下命令在仓库根目录的 Bash 中运行。

```sh
sdkmanager "platforms;android-37.0" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358" "platform-tools"
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android
pnpm install --frozen-lockfile
pnpm run build:android
```

构建脚本使用锁定的 Tauri CLI 初始化 Android 工程，生成启动图标，将受版本管理的 Kotlin 代码和备份策略写入工程，再打包 Release APK。执行签名、签名验证、16 KiB 对齐检查及清单核对后，APK 与校验文件保存在 `artifacts/android/<版本>/arm64-v8a/`。生成的 Android 工程位于 `src-tauri/gen/android/`，请在 `scripts/android/` 中维护改动。无需提交 Android Studio 工程、私钥或口令。

- 只准备工程可运行 `pnpm run prepare:android`。开发版应用 ID 带 `.debug` 后缀，调试清单允许访问本地开发服务器。
- 本地构建模拟器包可先执行 `rustup target add x86_64-linux-android`，再执行 `pnpm run build:android --emulator`。
- 工作流分别构建两个 ABI。模拟器任务在 Android 15 的全新设备上开启飞行模式，安装 x86_64 APK，通过系统界面测试建库、切后台锁定、强停重启和解锁。再通过系统文档选择器完成 Linux → Android → Linux 加密迁移，比较账号字段、收藏和排序，验证明文 JSON 导出风险提示与空库恢复，核对动态码、普通密钥、TOTP 原始密钥与备用码的验证流程，并导入浏览器 CSV 验证收藏、错误口令、重新验证与密码前导零。明文样例仅留在一次性模拟器内，测试结束后清理。模拟器结果不能代替 ARM64 真机、厂商文件提供程序和锁屏行为验证。

固定签名候选版本的构建、升级及验签见[Windows 与 Android 候选包签名](signing-windows-android.md)。
