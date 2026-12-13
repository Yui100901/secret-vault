# Linux 桌面版

首轮目标是 Ubuntu 24.04 LTS 的 x86_64 桌面版，包管理器中的架构为 `amd64`。提供未签名的 `.deb` 和 SHA-256 校验文件。其他发行版、旧版 Ubuntu 和 ARM 设备尚未验证。

## 安装与启动

1. 登录 GitHub，在 [Linux installer](https://github.com/Yui100901/secret-vault/actions/workflows/linux.yml) 选择与目标提交对应的成功构建，下载 `Secret-Vault-<版本>-linux-amd64` 并解压。构建产物保留 30 天。
2. 在只包含本次下载文件的目录执行下面的命令。先比较输出与构建摘要中的 SHA-256，再安装。若来源不明或校验失败，请停止安装。

```sh
sha256sum --check ./*.deb.sha256
sha256sum ./*.deb
sudo apt install ./Secret-Vault-*-linux-amd64.deb
```

3. 用普通用户从应用菜单打开 **Secret Vault**，或运行 `secret-vault`。首次使用设置主密码，退出后需重新解锁。APT 会解析 WebKitGTK 4.1、GTK 3 等依赖，缺少依赖时可能需要联网获取。安装完成后密码本可离线使用。

默认数据库位于 `~/.local/share/com.yui100901.secretvault/vault.sqlite3`。若设置了 `XDG_DATA_HOME`，则使用该目录下的 `com.yui100901.secretvault/vault.sqlite3`。保持同一登录用户和数据目录，不要用 sudo 启动应用。程序切换工作目录不会新建密码本。应用数据目录只允许当前用户访问，新导出的文件仅当前用户可读写。

## 升级、卸载与迁移

升级前先在「导出全部账号」中选择加密备份并单独设置文件密码。退出应用，校验新版包，使用同一条 `sudo apt install ./Secret-Vault-*-linux-amd64.deb` 命令安装新版。预发布版使用 Debian 的 `~` 排序，例如 `0.1.0~alpha.1` 低于正式版 `0.1.0`。

`sudo apt remove secret-vault` 会移除程序和菜单入口，保留用户主目录中的密码本。重装后可用原主密码解锁。换机时将 `.pvault` 文件带到新设备，新建并解锁目标密码本，在「导入账号」中输入文件密码并选择备份。比对条目、收藏顺序、TOTP 和备用码后再处理旧库。迁移期间避免使用明文中间文件。

## 从源码构建

按 [开发环境说明](../README.md#开发与验证) 准备 Node.js、pnpm、Rust 和系统依赖。在 Ubuntu 24.04 可使用下列命令。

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
