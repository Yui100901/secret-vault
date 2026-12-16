#!/bin/bash
# Sign only the archive already reviewed in the test build. No build hooks or
# package scripts run while using the protected Developer ID identity.
set +x
set -euo pipefail
cd "$(dirname "$0")/../.."
source scripts/macos/signing.sh
require_team
[[ ${SV_MAC_IDENTITY:-} =~ ^[A-Fa-f0-9]{40}$ && -n ${SV_MAC_NOTARY_PROFILE:-} &&
   ${SV_MAC_ZIP_SHA256:-} =~ ^[a-f0-9]{64}$ ]] ||
  { echo 'Expected signing identity, Keychain notary profile and reviewed ZIP digest.' >&2; exit 1; }
[[ "$(uname -s)/$(uname -m)" == Darwin/arm64 ]]
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
[[ "$version" == "$(node -p 'require("./package.json").version')" ]]
name="Secret-Vault-$version-macos-arm64"
dest="$PWD/artifacts/macos-release/$version"
[[ ! -e $dest && ! -L $dest ]] || { echo 'Refusing to overwrite signed packages.' >&2; exit 1; }
mkdir -p "$(dirname "$dest")"
stage=$(mktemp -d "$PWD/artifacts/macos-release/.stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
out="$stage/out"
mkdir "$out"
cp "artifacts/macos/$version/$name.app.zip" "$stage/input.zip"
[[ $(shasum -a 256 "$stage/input.zip" | cut -d' ' -f1) == "$SV_MAC_ZIP_SHA256" ]] ||
  { echo 'The APP.ZIP does not match the reviewed candidate.' >&2; exit 1; }
ditto -x -k "$stage/input.zip" "$stage/input"
app="$stage/input/Secret Vault.app"
check_app "$app" "$version" test
check_release_build "$app" "$version"
write_app_entitlements "$app" "$stage"
codesign --force --options runtime --timestamp --entitlements "$stage/entitlements.plist" \
  --sign "$SV_MAC_IDENTITY" "$app"
check_developer_id "$app" com.yui100901.secretvault
# ZIP containers cannot be stapled. Staple the app and then create both final containers.
ditto -c -k --sequesterRsrc --keepParent "$app" "$stage/submission.zip"
notarize "$stage/submission.zip" "$app" "$stage/app-result.json"
check_app "$app" "$version" release
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/$name.app.zip"
mkdir "$stage/image"
ditto "$app" "$stage/image/Secret Vault.app"
ln -s /Applications "$stage/image/Applications"
dmg="$out/$name.dmg"
hdiutil create -srcfolder "$stage/image" -format UDZO -fs HFS+ -volname 'Secret Vault' "$dmg"
codesign --timestamp --identifier com.yui100901.secretvault.dmg --sign "$SV_MAC_IDENTITY" "$dmg"
check_developer_id "$dmg" com.yui100901.secretvault.dmg
notarize "$dmg" "$dmg" "$stage/dmg-result.json"
(cd "$out" && shasum -a 256 "$name.dmg" "$name.app.zip" > "$name.sha256")
verify_release "$out" "$version"
printf 'SV_MAC_MANIFEST_SHA256=%s\n' "$(shasum -a 256 < "$out/$name.sha256" | cut -d' ' -f1)"
mv "$out" "$dest"
