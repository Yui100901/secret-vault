# Linux 桌面版

首轮目标是 Ubuntu 24.04 LTS 的 x86_64 桌面版，包管理器中的架构为 `amd64`。提供未签名的 `.deb` 和 SHA-256 校验文件。其他发行版、旧版 Ubuntu 和 ARM 设备尚未验证。

## 安装与启动

**[1.0.0](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) 的 Linux 包仅供试用。** 尚未经过大量测试，可能存在安装、兼容或运行问题。请先用虚构账号验证并保留可恢复的备份。

1. 在 [Releases](https://github.com/Yui100901/secret-vault/releases) 下载 `Secret-Vault-<版本>-linux-amd64.deb` 和同版 `SHA256SUMS`。开发测试也可从 [Linux installer](https://github.com/Yui100901/secret-vault/actions/workflows/linux.yml) 下载对应提交的成功构建并解压，使用随附的 `.deb.sha256`。
2. 在只放本次安装文件的目录执行 `sha256sum ./*.deb`，逐位核对清单中同名文件的摘要。若来源不明或校验失败，请停止安装。核对后再安装。

```sh
sudo apt install ./Secret-Vault-*-linux-amd64.deb
```

3. 用普通用户从应用菜单打开 **Secret Vault**，或运行 `secret-vault`。首次使用设置主密码，退出后需重新解锁。APT 会解析 WebKitGTK 4.1、GTK 3 等依赖，缺少依赖时可能需要联网获取。安装完成后密码本可离线使用。

默认数据库位于 `~/.local/share/com.yui100901.secretvault/vault.sqlite3`。若设置了 `XDG_DATA_HOME`，则使用该目录下的 `com.yui100901.secretvault/vault.sqlite3`。保持同一登录用户和数据目录，不要用 sudo 启动应用。程序切换工作目录不会新建密码本。应用数据目录只允许当前用户访问，新导出的文件仅当前用户可读写。

## 升级、卸载与迁移

升级前先在「导出全部账号」中选择加密备份并单独设置文件密码。退出应用，校验新版包，使用同一条 `sudo apt install ./Secret-Vault-*-linux-amd64.deb` 命令安装新版。预发布版使用 Debian 的 `~` 排序，例如 `0.1.0~alpha.1` 低于正式版 `0.1.0`。

`sudo apt remove secret-vault` 会移除程序和菜单入口，保留用户主目录中的密码本。重装后可用原主密码解锁。换机时将 `.pvault` 文件带到新设备，新建并解锁目标密码本，在「导入账号」中输入文件密码并选择备份。比对条目、收藏顺序、TOTP 和备用码后再处理旧库。迁移期间避免使用明文中间文件。

## 从源码构建

按 [开发环境说明](../README.zh-CN.md#开发与验证) 准备 Node.js、pnpm、Rust 和系统依赖。在 Ubuntu 24.04 可使用下列命令。

```sh
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf desktop-file-utils
pnpm install --frozen-lockfile
pnpm run build:linux
```

输出位于 `artifacts/linux/<版本>/`。可以在 Actions 中手动运行 Linux installer。工作流另外构建同一源码的 `0.0.0` 测试包用于升级，用户下载的压缩包仅包含当前版本及校验文件。

首轮暂缓 AppImage。它需要额外验证不同基础系统的 glibc、WebKitGTK、图形驱动与 FUSE 挂载兼容性。`.deb` 使用发行版提供的 WebKitGTK，可通过系统包管理器获得运行库更新。

## 验证边界

- 干净的 Ubuntu 24.04 容器验证安装、运行库解析、文件完整性与卸载。容器不承担图形界面测试。
- Ubuntu 24.04 托管机通过 Xvfb 启动已安装的菜单入口，用两个不同 UID 检查数据隔离。测试库使用仓库中的虚构记录。升级后在 Weston 无头 Wayland 会话启动程序，核对原主密码、账号、收藏顺序、敏感字段重验与 TOTP，并比较升级前后和卸载前后的数据库摘要。
- 跨平台流程以同一套虚构数据在 Linux 和 macOS 间往返传递加密备份。安装版界面任务在独立的 Xvfb/Openbox 与无头 Sway 会话中，通过 WebKitWebDriver 测试建库、TOTP 复制、重验、原生文件选择器、失焦隐藏、导出权限和锁定时保留外部剪贴板内容。X11 通过键盘操作原生文件选择器。Wayland 通过仅供测试的 GTK 模块选择指定样例并确认，文件仍由已安装的应用读写，模块不随 DEB 分发。该测试不覆盖 Wayland 的键盘输入。虚拟显示无法覆盖所有 GNOME、KDE、显卡和输入法环境。

## 稳定分发的签名清单

本节用于未来带签名清单的稳定分发。1.0 的 Linux 试用包只提供上面的文件摘要。

上述测试包仍提供未签名摘要。稳定版另附同名的 `.deb.sha256` 清单和 `.deb.sha256.sig` 二进制 Ed25519 签名。签名覆盖单行清单中的完整 DEB 文件名及 SHA-256。即使 Release 另有跨端 `SHA256SUMS`，也要保留这两个文件。

### 用户验证

在首次正式分发前，维护者需在 [#22](https://github.com/Yui100901/secret-vault/issues/22) 登记公钥版本、有效范围、可信获取地址和指纹，在经复核的发布说明中提供同一公钥的链接。请先通过已有可信副本或独立渠道确认指纹。指纹使用 Ed25519 公钥的 DER SubjectPublicKeyInfo 计算 SHA-256，共 64 位小写十六进制字符。与安装包一起下载的未知公钥不能单独证明身份。尚无可信指纹时，保留待验状态。

在干净的 Ubuntu 24.04 中将 DEB、清单和签名放入同一目录。使用可信仓库副本中的验证脚本和系统 OpenSSL 3，替换下列占位值。只有公钥、签名、文件名、包摘要、包名、版本和架构全部通过后才继续安装。

```sh
export SV_DEB_PUBLIC_KEY="$HOME/.config/secret-vault/publisher.pub"
export SV_DEB_KEY_SHA256='<经独立核对的公钥指纹>'
deb="$HOME/Downloads/Secret-Vault-<版本>-linux-amd64.deb"
bash scripts/linux/manifest.sh verify "$deb" && sudo apt install "$deb"
```

### 维护者签名

1. 在不接触签名密钥的环境运行 `pnpm run build:linux` 并完成测试。记录提交、文件树、构建链接、文件名和审核通过的 DEB 摘要。
2. 在受保护主机使用已复核的同一提交，将原包放入 `artifacts/linux/<版本>/`。核对公钥并设置前述两个环境变量。使用库外、仅密钥所有者可读的 Ed25519 私钥文件，权限为 0400 或 0600。正式私钥应加密，口令仅在 OpenSSL 交互提示中提供。不得把私钥或口令写入仓库、环境日志或构建附件。
3. 执行下列命令。签名模式直接核对已测文件并签署清单，成功后才生成 `artifacts/linux-release/<版本>/`。签名身份不匹配或已有同版本签名目录都会中止。再次独立验签后只分发三个文件，登记最终摘要与公钥指纹。

```sh
SV_DEB_SIGNING_KEY='/受保护目录/ed25519.key' \
SV_DEB_SHA256='<已审核的 DEB 摘要>' \
bash scripts/linux/package.sh --release
```

私钥应有独立加密备份，离线保存并定期做恢复演练。常规轮换时用旧密钥签署新指纹及生效版本，保留旧公钥用于历史包核验。怀疑密钥泄露时立即暂停分发，公开受影响版本，通过独立渠道确认替代公钥并用新版本重新签发。

`bash scripts/linux/test-manifest.sh` 仅使用临时密钥和空测试包，覆盖错误身份、私钥权限过宽、文件缺失或篡改、错误文件名和重复分发。即使签名有效，清单包含多条记录或 DEB 内部包名不符也需拒绝。隔离的托管安装测试可用 `bash scripts/linux/smoke.sh --release` 对签名目录先验签再安装，需预备测试基线和验证公钥。真实签名、干净系统安装、X11 和 Wayland 结果分别回填 [#22](https://github.com/Yui100901/secret-vault/issues/22) 与 [#56](https://github.com/Yui100901/secret-vault/issues/56)。
