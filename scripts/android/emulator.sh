#!/usr/bin/env bash
# The emulator uses a fresh AVD. Never install on a connected personal device.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" = true && "${SV_TEST_RUNNER:-}" = github-hosted ]] || exit 2
export ANDROID_SERIAL=emulator-5554
export ANDROID_AVD_HOME="$RUNNER_TEMP/avd"
mkdir -p "$ANDROID_AVD_HOME"
image="system-images;android-35;google_apis;x86_64"
sdkmanager "emulator" "$image"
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
adb shell settings put secure show_ime_with_hard_keyboard 0
adb shell cmd connectivity airplane-mode enable
[[ "$(adb shell settings get global airplane_mode_on | tr -d '\r')" = 1 ]]
adb install "$1"
python3 scripts/android/smoke.py
