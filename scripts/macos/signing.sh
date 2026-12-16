# Sourced by package.sh, smoke.sh and the standalone release verifier.
# All callers enable errexit and pipefail. A failed check must stop distribution.

# Resolve this before verify_release changes into the download directory.
sv_tauri_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../src-tauri" && pwd -P)

check_release_build() {
  local info="$1/Contents/Info.plist" tag=$2 expected
  expected=$(plutil -extract bundle.macOS.bundleVersion raw "$sv_tauri_dir/tauri.macos.conf.json") || return 1
  [[ $expected =~ ^[1-9][0-9]*$ &&
     $tag == "$(plutil -extract version raw "$sv_tauri_dir/tauri.conf.json")" &&
     $expected == "$(plutil -extract CFBundleVersion raw "$info")" ]] ||
    { echo 'Version or CFBundleVersion differs from the reviewed checkout.' >&2; return 1; }
}

require_team() {
  [[ ${SV_MAC_TEAM_ID:-} =~ ^[A-Z0-9]{10}$ ]] ||
    { echo 'Set the independently verified Developer ID team.' >&2; return 1; }
}

sv_decode_profile() {
  security cms -D -i "$1" -o "$2"
}

# Hardened runtime needs the camera entitlement. Touch ID also requires an
# authorized app identifier for the app's private data protection Keychain.
# Never copy arbitrary entitlements from the supplied profile into a build.
write_app_entitlements() {
  local app=$1 stage=$2 profile=${SV_MAC_PROFILE:-} expected
  local output="$stage/entitlements.plist" decoded="$stage/profile.plist"
  plutil -create xml1 "$output" || return 1
  /usr/libexec/PlistBuddy -c 'Add :com.apple.security.device.camera bool true' "$output" || return 1
  [[ -n $profile ]] || return 0
  require_team || return 1
  [[ -s "$profile" && -f "$profile" && ! -L "$profile" ]] || return 1
  expected="$SV_MAC_TEAM_ID.com.yui100901.secretvault"
  cp "$profile" "$stage/input.provisionprofile" || return 1
  sv_decode_profile "$stage/input.provisionprofile" "$decoded" || return 1
  [[ $(/usr/libexec/PlistBuddy -c 'Print :TeamIdentifier:0' "$decoded") == "$SV_MAC_TEAM_ID" &&
     $(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.application-identifier' "$decoded") == "$expected" ]] ||
    { echo 'Provisioning profile does not match the expected team and bundle identifier.' >&2; return 1; }
  [[ ! -e "$app/Contents/embedded.provisionprofile" && ! -L "$app/Contents/embedded.provisionprofile" ]] || return 1
  cp "$stage/input.provisionprofile" "$app/Contents/embedded.provisionprofile" || return 1
  /usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $expected" \
    -c "Add :com.apple.developer.team-identifier string $SV_MAC_TEAM_ID" "$output"
}

check_developer_id() {
  local file=$1 identifier=$2
  require_team || return 1
  # Require the Apple Developer ID Application certificate extension, our
  # team and the expected code identifier, not just any valid signature.
  codesign --verify --strict -R="anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$SV_MAC_TEAM_ID\" and identifier \"$identifier\"" "$file"
}

check_app() {
  local bundle="$1" tag="$2" mode="$3" info="$1/Contents/Info.plist"
  local identifier=com.yui100901.secretvault
  codesign --verify --strict --deep "$bundle"
  [[ "$(plutil -extract CFBundleIdentifier raw "$info")" == "$identifier" ]]
  [[ "$(plutil -extract CFBundleShortVersionString raw "$info")" == "$tag" ]]
  [[ "$(plutil -extract LSMinimumSystemVersion raw "$info")" == 12.0 ]]
  local camera
  camera=$(plutil -extract NSCameraUsageDescription raw "$info") || return 1
  [[ -n $camera ]] || return 1
  [[ "$(lipo -archs "$bundle/Contents/MacOS/secret-vault")" == arm64 ]]
  [[ -s "$bundle/Contents/Resources/$(plutil -extract CFBundleIconFile raw "$info")" ]]
  case $mode in
    test) codesign --display --verbose=2 "$bundle" 2>&1 | grep -F 'Signature=adhoc' ;;
    release)
      check_release_build "$bundle" "$tag"
      check_developer_id "$bundle" "$identifier"
      xcrun stapler validate "$bundle"
      spctl --assess --type execute --verbose=2 "$bundle"
      ;;
    *) return 2 ;;
  esac
  echo "PASS arm64 $mode app, icon, bundle ID and version $tag"
}

notarize() {
  local submission=$1 target=$2 result=$3
  # The profile references credentials provisioned in the signing host's
  # Keychain. Never take Apple ID passwords or API key contents as arguments.
  xcrun notarytool submit "$submission" --keychain-profile "$SV_MAC_NOTARY_PROFILE" \
    --wait --output-format json > "$result" || return 1
  [[ $(plutil -extract status raw "$result") == Accepted ]] ||
    { echo 'Apple did not accept the submission.' >&2; return 1; }
  xcrun stapler staple "$target" || return 1
  xcrun stapler validate "$target"
}

verify_release() (
  local dir=$1 tag=$2 name="Secret-Vault-$2-macos-arm64" tmp mounted=no
  require_team
  [[ $tag =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]
  tmp=$(mktemp -d)
  trap 'if [[ $mounted == yes ]]; then hdiutil detach "$tmp/image" || exit 1; fi; rm -rf "$tmp"' EXIT
  cd "$dir"
  local file
  for file in "$name.dmg" "$name.app.zip" "$name.sha256"; do
    [[ -s $file && -f $file && ! -L $file ]] || { echo "Invalid release file: $file" >&2; exit 1; }
  done
  shasum -a 256 "$name.dmg" "$name.app.zip" > "$tmp/digests"
  cmp "$tmp/digests" "$name.sha256"
  check_developer_id "$name.dmg" com.yui100901.secretvault.dmg
  xcrun stapler validate "$name.dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$name.dmg"
  hdiutil verify "$name.dmg"
  mkdir "$tmp/image"
  hdiutil attach -nobrowse -readonly -mountpoint "$tmp/image" "$name.dmg"
  mounted=yes
  [[ $(readlink "$tmp/image/Applications") == /Applications ]]
  ditto "$tmp/image/Secret Vault.app" "$tmp/Secret Vault.app"
  hdiutil detach "$tmp/image"
  mounted=no
  ditto -x -k "$name.app.zip" "$tmp/archive"
  local app="$tmp/Secret Vault.app" archive="$tmp/archive/Secret Vault.app" build
  check_app "$app" "$tag" release
  check_app "$archive" "$tag" release
  cmp "$app/Contents/MacOS/secret-vault" "$archive/Contents/MacOS/secret-vault"
  build=$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")
  echo "PASS Developer ID $SV_MAC_TEAM_ID, notarized DMG and APP.ZIP, build $build"
  cat "$tmp/digests"
)
