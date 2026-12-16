#!/usr/bin/env bash
# The emulator uses a fresh AVD. Never install on a connected personal device.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" = true && "${SV_TEST_RUNNER:-}" = github-hosted ]] || exit 2
export PATH="$ANDROID_HOME/cmdline-tools/latest/bin:$ANDROID_HOME/platform-tools:$PATH"
export ANDROID_SERIAL=emulator-5554
export ANDROID_AVD_HOME="$RUNNER_TEMP/avd"
mkdir -p "$ANDROID_AVD_HOME"
image="system-images;android-35;google_apis;x86_64"
sdkmanager "emulator" "$image" "platforms;android-35"
echo no | avdmanager create avd --name vault-ci --package "$image" --device pixel_5
echo "hw.keyboard=yes" >> "$ANDROID_AVD_HOME/vault-ci.avd/config.ini"
sudo chgrp "$(id -gn)" /dev/kvm
sudo chmod g+rw /dev/kvm
"$ANDROID_HOME/emulator/emulator" -avd vault-ci -port 5554 -no-window -no-boot-anim \
  -no-snapshot -no-audio -gpu swiftshader_indirect -camera-back none -memory 2048 \
  > "$RUNNER_TEMP/emulator.log" 2>&1 &
emulator=$!
trap 'kill "$emulator" 2>/dev/null || true' EXIT
timeout 150 adb wait-for-device || { tail -25 "$RUNNER_TEMP/emulator.log"; exit 1; }
timeout 180 bash -c 'until [[ "$(adb shell getprop sys.boot_completed | tr -d "\r")" = 1 ]]; do sleep 2; done'
adb shell input keyevent KEYCODE_WAKEUP
adb shell wm dismiss-keyguard
adb shell wm size 1080x3040
adb shell wm density 340
adb shell settings put secure show_ime_with_hard_keyboard 0
adb shell cmd connectivity airplane-mode enable
[[ "$(adb shell settings get global airplane_mode_on | tr -d '\r')" = 1 ]]
adb install "$1"
# Only synthetic fixtures cross platform boundaries. Never read a host vault.
relay=$(mktemp -d "$RUNNER_TEMP/relay-XXXXXXXX")
platform="$ANDROID_HOME/platforms/android-35"
javac -encoding UTF-8 --release 8 -d "$relay" \
  -cp "$platform/uiautomator.jar:$platform/android.jar:$platform/optional/android.test.base.jar" \
  scripts/android/VerifyDisclosure.java
"$ANDROID_HOME/build-tools/36.0.0/d8" --min-api 35 --lib "$platform/android.jar" \
  --classpath "$platform/uiautomator.jar" --output "$relay/disclosure.jar" \
  "$relay/qa/secretvault/VerifyDisclosure.class"
adb push "$relay/disclosure.jar" /data/local/tmp/disclosure.jar
adb shell chmod 444 /data/local/tmp/disclosure.jar
SV_RELAY_OUT="$relay/DesktopVault.pvault" cargo test --locked -p vault-core --test platform linked_encrypted_relay -- --exact
adb push "$relay/DesktopVault.pvault" /sdcard/Download/
adb push crates/vault-core/tests/fixtures/csv/01-chromium.csv /sdcard/Download/BrowserAccounts.csv
for file in DesktopVault.pvault BrowserAccounts.csv; do
  adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d "file:///sdcard/Download/$file"
done
python3 -u scripts/android/smoke.py
adb pull /sdcard/Download/secret-vault.pvault "$relay/AndroidVault.pvault"
SV_RELAY_IN="$relay/AndroidVault.pvault" cargo test --locked -p vault-core --test platform linked_encrypted_relay -- --exact
echo "PASS Linux to Android to Linux v2 fields, linked accounts and layout"
