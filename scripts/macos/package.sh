#!/bin/bash
# Default builds remain ad hoc. Protected signing only accepts a reviewed archive.
set +x
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $# -eq 0 || ( $# -eq 1 && ( $1 == --with-baseline || $1 == --release ) ) ]] || exit 2
if [[ ${1:-} == --release ]]; then
  exec bash scripts/macos/release.sh
fi
[[ "$(uname -s)/$(uname -m)" == Darwin/arm64 && "$(rustc -vV)" == *"host: aarch64-apple-darwin"* ]] ||
  { echo "Use an Apple Silicon Mac with native Rust." >&2; exit 1; }

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/src-tauri/target}"
export MACOSX_DEPLOYMENT_TARGET=12.0
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
[[ "$version" == "$(node -p 'require("./package.json").version')" ]]
app="$CARGO_TARGET_DIR/release/bundle/macos/Secret Vault.app"
dest="$PWD/artifacts/macos/$version"
name="Secret-Vault-$version-macos-arm64"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

build_app() {
  pnpm tauri build --ci --no-sign --bundles app "$@" -- --locked
  [[ "$(lipo -archs "$app/Contents/MacOS/secret-vault")" == arm64 ]]
  codesign --force --sign - --timestamp=none "$app"
  codesign --verify --strict --deep "$app"
}

if [[ "${1:-}" == --with-baseline ]]; then
  build_app --config '{"version":"0.0.0","bundle":{"macOS":{"bundleVersion":"0"}}}'
  mkdir -p "$CARGO_TARGET_DIR/installer-test"
  ditto "$app" "$CARGO_TARGET_DIR/installer-test/Secret Vault.app"
fi

build_app
info="$app/Contents/Info.plist"
build=$(node -p 'require("./src-tauri/tauri.macos.conf.json").bundle.macOS.bundleVersion')
[[ $(plutil -extract CFBundleShortVersionString raw "$info") == "$version" ]]
[[ $(plutil -extract CFBundleVersion raw "$info") == "$build" ]]
mkdir -p "$dest"
ditto "$app" "$stage/Secret Vault.app"
ln -s /Applications "$stage/Applications"
# hdiutil does not require Apple Events permissions for Finder scripting.
hdiutil create -ov -srcfolder "$stage" -format UDZO -fs HFS+ -volname 'Secret Vault' "$dest/$name.dmg"
hdiutil verify "$dest/$name.dmg"
cd "$dest"
ditto -c -k --keepParent "$app" "$name.app.zip"
shasum -a 256 "$name.dmg" "$name.app.zip" | tee "$name.sha256"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  printf 'version=%s\nname=%s\n' "$version" "$name" >> "$GITHUB_OUTPUT"
fi
