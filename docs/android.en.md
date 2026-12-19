# Android installation and builds

English · [简体中文](android.md) · [User guide](user-guide.en.md) · [Security](../SECURITY.en.md)

Secret Vault 1.0 targets **ARM64 phones running Android 10 or later** with a recent Android System WebView. The application ID is `com.yui100901.secretvault`.

We tested on an Android 17 ARM64 phone. Android 15 checks ran only on an x86_64 emulator. Other Android versions remain unverified. The APK retains `minSdk 24` for installation. Versions below Android 10 are unsupported even if the APK installs. The x86_64 build is for emulator tests only.

## Install and upgrade

### Release certificate

1. Download the release-signed `Secret-Vault-<version>-android-arm64-v8a.apk` and its matching `SHA256SUMS` from the [latest stable release](https://github.com/Yui100901/secret-vault/releases/latest). See the [1.0.0 release notes](release-1.0.md) for the certificate fingerprint and build number. Avoid files with `-test` when updating.
2. [Check the APK digest](../README.md#check-the-download). With Android Build Tools, run `apksigner verify --verbose --print-certs filename.apk`. Compare the certificate's SHA-256 fingerprint with the trusted release fingerprint. The file digest and certificate fingerprint are different values.
3. Before upgrading, save an encrypted backup outside the app and verify recovery. Open the APK with the system installer and check the app name and source. Update in place only if the application ID and certificate match and the build number increases. Unlock with your original master password and check accounts, one-time codes and order.
4. If installation reports a conflict, keep the old app. **Uninstalling or clearing app data deletes the local vault.** Export a `.pvault` from the old app. Import it on another trusted device and check everything before considering a change of certificate and transferring the data back. See [import and migration](user-guide.en.md#import-and-migration).

### Temporary test certificate

1. Sign in to GitHub and download the ARM64 artifact from the successful [Android test APK workflow](https://github.com/Yui100901/secret-vault/actions/workflows/android.yml) for the intended commit. Extract `Secret-Vault-<version>-android-arm64-v8a-test.apk` and its `.sha256` file.
2. In the extracted directory run `sha256sum -c *.apk.sha256`. On Windows use `Get-FileHash .\*.apk -Algorithm SHA256` and compare the result with the checksum and GitHub build summary. Stop if the source or digest is unexpected.
3. Transfer the APK, open it with the system installer and confirm the name and source. Use fictional data and set a master password. If supported, enable strong biometrics now or later in **Settings** under **Security and unlock**.

**The test signature changes between workflow builds.** The temporary private key is deleted after the build. Do not rely on in-place upgrades between test builds or when switching to the release certificate. Verify a transfer before removing the old build.

## On the phone

- The app keeps the vault in its private `no_backup/vault.sqlite3`. Automatic system backup and device-to-device copying are disabled. Save an encrypted backup outside the app.
- The release APK requests neither internet access nor unrestricted storage access. Choose a local document using the system file picker. Use a new filename for exports. If the phone locks or the 90-second picker window expires, unlock the vault and select again.
- The app asks for camera permission only when you start scanning. If you decline, enter the secret manually or import an image. See [one-time codes](user-guide.en.md#one-time-codes-and-backup-codes).
- Android manages biometric retries and cooldowns. Unlocking the vault with its master password cannot reset the system counter. See [fingerprint retries](user-guide.en.md#fingerprint-retries-on-android).
- For the complete offline manual, select **User guide** on the creation screen, unlock screen or below the account list. Change the app language first to choose the language of the manual.

## Build from source

Install Node.js 24, pnpm 11.25.0, stable Rust, JDK 21 and the [Android SDK command-line tools](https://developer.android.com/tools). Set `ANDROID_HOME` and `JAVA_HOME`. Add the SDK command-line tools and the JDK `bin` directory to your PATH. Run these commands in Bash at the repository root.

```sh
sdkmanager "platforms;android-37.0" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358" "platform-tools"
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android
pnpm install --frozen-lockfile
pnpm run build:android
```

The build script uses the pinned Tauri CLI to initialize the Android project, generates launcher icons and installs the version-controlled Kotlin code and backup policies. After packaging, signing, signature verification, 16 KiB alignment checks and manifest checks, the APK and checksum appear in `artifacts/android/<version>/arm64-v8a/`. Maintain changes in `scripts/android/`. The generated project lives in `src-tauri/gen/android/`. Keep generated Android Studio projects, private keys and passwords out of Git.

- To prepare the project alone, run `pnpm run prepare:android`. The development ID ends in `.debug`. Its debug manifest permits the local development server.
- For an emulator, run `rustup target add x86_64-linux-android` followed by `pnpm run build:android --emulator`.
- CI builds both ABIs. The Android 15 emulator runs in airplane mode and checks setup, background locking, restart, unlock and encrypted transfer from Linux to Android and back. It compares fields, favorites and sorting, checks plaintext warnings and empty-vault restore, exercises access to codes, keys, TOTP secrets and backup codes, and imports a browser CSV to check favorites, password errors, verification and leading zeros. Plaintext samples stay on the disposable emulator and are cleaned up. ARM64 phones, vendor file providers and actual screen locks need separate device evidence.

Additional maintainer notes in Chinese cover [Android integration](android-native.md) and [release signing](signing-windows-android.md#android-arm64).
