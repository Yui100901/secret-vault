#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ "${GITHUB_ACTIONS:-}" == true && "${SV_TEST_RUNNER:-}" == github-hosted && "$(uname -m)" == arm64 ]] ||
  { echo "Requires an isolated Apple Silicon runner." >&2; exit 1; }

version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
id=com.yui100901.secretvault
app="$HOME/Applications/Secret Vault.app"
data="$HOME/Library/Application Support/$id"
export SV_TEST_DATABASE="$data/vault.sqlite3"
[[ ! -e "$app" && ! -L "$app" && ! -e "$data" && ! -L "$data" ]] ||
  { echo "Refusing to touch an existing installation or database." >&2; exit 1; }
package="$PWD/artifacts/macos/$version"
name="Secret-Vault-$version-macos-arm64"
work=$(mktemp -d)
mount="$work/image"
mkdir -p "$mount" "$HOME/Applications"
cleanup() {
  if [[ -d "$mount/Secret Vault.app" ]]; then hdiutil detach "$mount"; fi
}
trap cleanup EXIT

check_app() {
  local bundle="$1" tag="$2" info="$1/Contents/Info.plist"
  codesign --verify --strict --deep "$bundle"
  codesign --display --verbose=2 "$bundle" 2>&1 | grep -F 'Signature=adhoc'
  [[ "$(plutil -extract CFBundleIdentifier raw "$info")" == "$id" ]]
  [[ "$(plutil -extract CFBundleShortVersionString raw "$info")" == "$tag" ]]
  [[ "$(plutil -extract LSMinimumSystemVersion raw "$info")" == 12.0 ]]
  [[ "$(lipo -archs "$bundle/Contents/MacOS/secret-vault")" == arm64 ]]
  [[ -s "$bundle/Contents/Resources/$(plutil -extract CFBundleIconFile raw "$info")" ]]
  echo "PASS arm64 ad hoc app, icon, bundle ID and version $tag"
}
launch_and_quit() {
  open -n "$app"
  "$work/check-launch" "$app" "$id"
  [[ -s "$SV_TEST_DATABASE" ]]
}
fixture() {
  SV_TEST_PHASE="$1" cargo test --locked -p vault-core --test platform installed_vault -- --ignored --exact
}
digest() { shasum -a 256 "$SV_TEST_DATABASE" | cut -d' ' -f1; }

sw_vers
uname -m
swiftc scripts/macos/check-launch.swift -o "$work/check-launch"
(cd "$package" && shasum -a 256 -c "$name.sha256")
ditto -x -k "$package/$name.app.zip" "$work/archive"
check_app "$work/archive/Secret Vault.app" "$version"

# Baseline built from the same source, with a lower version for upgrade testing.
ditto "${CARGO_TARGET_DIR:-$PWD/src-tauri/target}/installer-test/Secret Vault.app" "$app"
check_app "$app" 0.0.0
launch_and_quit
fixture create
launch_and_quit
fixture verify
before=$(digest)
mv "$app" "$work/previous.app"

hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$package/$name.dmg"
[[ "$(readlink "$mount/Applications")" == /Applications ]]
ditto "$mount/Secret Vault.app" "$app"
hdiutil detach "$mount"
check_app "$app" "$version"
cmp "$work/archive/Secret Vault.app/Contents/MacOS/secret-vault" "$app/Contents/MacOS/secret-vault"
[[ "$(digest)" == "$before" ]]
launch_and_quit
fixture verify
launch_and_quit
fixture verify
before=$(digest)
mv "$app" "$work/removed.app"
[[ "$(digest)" == "$before" ]]
echo 'PASS upgrade, repeated restart, and application removal retained the private vault'
