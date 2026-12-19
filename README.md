# Secret Vault

English · [简体中文](README.zh-CN.md)

Secret Vault is an offline password manager for accounts, passwords, keys and one-time codes. Each device stores its own vault. You don't need an online account. There is no cloud sync.

By default, switching apps hides revealed values immediately and locks the vault after 30 seconds. Adjust these settings separately under [Background protection](docs/user-guide.en.md#background-protection).

[Download the latest release](https://github.com/Yui100901/secret-vault/releases/latest) · [User guide](docs/user-guide.en.md) · [Security](SECURITY.en.md) · [Development](#development-and-checks)

## Download and install

**[Secret Vault 1.0.0](https://github.com/Yui100901/secret-vault/releases/tag/v1.0.0) officially supports Windows x64 and Android ARM64.** We recommend upgrading from 0.x to the latest stable release. If you already have a vault, [back it up and verify the copy](docs/user-guide.en.md#import-and-migration) before upgrading, switching packages or uninstalling.

Choose one package for your operating system and processor. Download `SHA256SUMS` from the same release. See the [1.0.0 file list and signing details](docs/release-1.0.md).

| Platform | Choose one file ending in | Distribution |
| --- | --- | --- |
| [Windows 10 22H2 or 11, x64](#windows) | `-windows-x64-setup.exe` or `-windows-x64-portable.zip` | Unsigned installer and portable app |
| [Android 10 or later, ARM64](docs/android.en.md) | `-android-arm64-v8a.apk` | APK signed with the project's long-term release certificate |
| [Ubuntu 24.04, amd64](#linux-and-macos-previews) | `-linux-amd64.deb` | Unsigned preview |
| [macOS 12 or later, Apple Silicon](#linux-and-macos-previews) | `-macos-arm64.dmg` or `-macos-arm64.app.zip` | Ad hoc signed preview, no notarization |

**Test coverage** — We tested with a standard user account on Windows 10 22H2 x64 with WebView2 already installed and on an Android 17 ARM64 phone. Android 15 checks used an x86_64 emulator. We have not verified Windows 11, clean Windows installations or other Android versions. The online setup and offline prompts on systems without WebView2 also remain unverified.

**Linux and macOS are previews with limited testing. Installation, compatibility and reliability are not guaranteed.** Try them with sample data first. The project has not undergone an independent security audit.

### Check the download

Compare the SHA-256 digest of your download with the line for its **exact filename** in `SHA256SUMS`. Stop if the source is unclear or the digest differs. Matching digests alone cannot identify the publisher.

```powershell
# Windows PowerShell, in the download directory
Get-FileHash .\Secret-Vault-* -Algorithm SHA256
Get-Content .\SHA256SUMS
```

On Linux run `sha256sum Secret-Vault-*`. On macOS run `shasum -a 256 Secret-Vault-*`. You can check the APK on a computer before transferring it to your phone. GitHub Actions test artifacts include separate `.sha256` files. A `-test.apk` uses a temporary certificate and cannot update a release-signed installation.

## Windows

Both packages require WebView2. Windows may display an unknown publisher warning.

- **Installer** — Run the EXE and follow the prompts. It installs for the current user under `%LOCALAPPDATA%\Secret Vault`. If WebView2 is missing, the bootstrapper needs an internet connection. Start the app from the Start menu.
- **Portable** — On a computer with WebView2, extract the entire ZIP to a separate folder and run `secret-vault.exe`. Close the app before extracting a newer ZIP into a new folder. Avoid running inside the archive.

For one Windows user, the installed, portable and desktop development builds share `%LOCALAPPDATA%\com.yui100901.secretvault\vault.sqlite3`. Run only one at a time. Copying or deleting the program folder leaves the vault in place.

To upgrade, close the app and run the newer installer as the same Windows user. Downgrades are blocked. Unlock with your existing master password and check the contents.

The uninstaller keeps your vault by default. **Confirming deletion of app data permanently removes the vault shared by the installed and portable apps.** Choose **No** to cancel and keep both the app and the vault. Save and verify an encrypted backup outside the app before deleting data.

## Android

Use the system package installer to open the APK. Android System WebView must be available. An in-place update requires a compatible version, the same application ID and the same signing certificate. **Uninstalling or clearing app data deletes the local vault.** If the certificates differ, follow [the migration steps](docs/android.en.md#install-and-upgrade) before removing anything.

## Linux and macOS previews

- **Ubuntu** — In a directory containing a single matching package, run `sudo apt install ./Secret-Vault-*-linux-amd64.deb`. See the [Linux build notes in Chinese](docs/linux.md).
- **macOS** — Open the DMG or extract the APP.ZIP, then move Secret Vault to Applications. macOS may block an unnotarized app. Keep system protections enabled. See the [macOS build notes in Chinese](docs/macos.md).

## Development and checks

The project uses Tauri 2, React, TypeScript, Rust and SQLite. Install Node.js 24, the pnpm 11 version pinned in `package.json`, stable Rust and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). Windows development requires MSVC C++ build tools and WebView2. Use a separate test user and fictional data.

```sh
git clone https://github.com/Yui100901/secret-vault.git
cd secret-vault
pnpm install --frozen-lockfile
pnpm tauri dev
```

`pnpm dev` starts the frontend alone. Vault creation, file pickers and clipboard operations need the native process. The UI and [translations](src/i18n) live in `src`, platform integrations in `src-tauri` and the vault core in `crates/vault-core`.

The app bundles the [English](docs/user-guide.en.md) and [Chinese](docs/user-guide.md) guides for offline reading. Update both files when instructions change. Each second-level heading becomes a chapter. Use plain paragraphs, lists, tables and local chapter links so the same content works on GitHub and in the app.

```sh
pnpm check
pnpm run test:ui
cargo test --locked -p vault-core -- --test-threads=2
cargo clippy --locked --all-targets -- -D warnings
node scripts/check-build.mjs
pnpm run build:desktop:debug
```

UI tests simulate native calls and use Chrome or the Chromium executable specified by `SV_CHROME`. The desktop debug build produces no installer. Build release packages on the target platform.

| Platform | Command | Additional requirements and output |
| --- | --- | --- |
| Windows x64 | `pnpm run build:windows` | 7-Zip in its default location, EXE and ZIP |
| [Android](docs/android.en.md) | `pnpm run build:android` | JDK, SDK and NDK, test APK |
| Linux | `pnpm run build:linux` | WebKitGTK 4.1 and system dependencies, DEB |
| macOS | `pnpm run build:macos` | Apple Silicon, DMG and APP.ZIP |

[Snapshot and recovery details](docs/snapshots.en.md) · [1.0.0 release notes in English and Chinese](docs/release-1.0.md)

Maintainer notes in Chinese cover [candidate checks](docs/candidate.md), [Windows distribution and Android signing](docs/signing-windows-android.md) and [rollback practice](docs/rollback-drill.md).
