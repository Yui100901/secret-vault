#!/bin/bash
# No Apple credentials, signing or live submissions. On macOS also challenge
# the production verifier with the ad hoc archive built by the test job.
set -euo pipefail
cd "$(dirname "$0")/../.."
source scripts/macos/signing.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
reject() {
  if "$@" >/dev/null 2>&1; then echo 'Unexpected acceptance by release checks.' >&2; exit 1; fi
}
unset SV_MAC_TEAM_ID SV_MAC_IDENTITY SV_MAC_NOTARY_PROFILE SV_MAC_ZIP_SHA256 SV_MAC_MANIFEST_SHA256
reject bash scripts/macos/package.sh --release
export SV_MAC_TEAM_ID=ZZZZZZZZZZ
reject bash scripts/macos/package.sh --release
if [[ $(uname -s) == Darwin ]]; then
  version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
  dir="artifacts/macos/$version"
  ditto -x -k "$dir/Secret-Vault-$version-macos-arm64.app.zip" "$tmp/archive"
  bundle="$tmp/archive/Secret Vault.app"
  check_app "$bundle" "$version" test
  check_release_build "$bundle" "$version"
  reject check_developer_id "$bundle" com.yui100901.secretvault
  reject bash scripts/macos/verify-release.sh "$dir" "$version"
  SV_MAC_MANIFEST_SHA256=$(shasum -a 256 < "$dir/Secret-Vault-$version-macos-arm64.sha256" | cut -d' ' -f1)
  export SV_MAC_MANIFEST_SHA256
  reject bash scripts/macos/verify-release.sh "$dir" "$version"
else
  # Local non-Apple check of notary result handling only.
  plutil() { node -p 'JSON.parse(require("fs").readFileSync(process.argv[1])).status' "$4"; }
fi

# Two packages can have matching build numbers and still both be stale.
(
  plutil() {
    case "$2" in
      bundle.macOS.bundleVersion) echo 12 ;;
      version) echo 0.12.0 ;;
      CFBundleVersion) echo "$fixture_build" ;;
      *) return 1 ;;
    esac
  }
  fixture_build=12
  check_release_build app 0.12.0
  reject check_release_build app 0.11.0
  fixture_build=11
  reject check_release_build app 0.12.0
)

SV_MAC_NOTARY_PROFILE=synthetic
xcrun() {
  case "$1 $2" in
    'notarytool submit') printf '{"status":"%s"}\n' "$result_status"; return "$result_code" ;;
    'stapler staple') [[ $staple_code == 0 ]] || return 1; touch "$tmp/stapled" ;;
    'stapler validate') [[ -e "$tmp/stapled" ]] ;;
    *) return 1 ;;
  esac
}
staple_code=0
result_status=Invalid
result_code=0
reject notarize input.zip app "$tmp/result.json"
[[ ! -e $tmp/stapled ]]
result_status=Accepted
result_code=1
reject notarize input.zip app "$tmp/result.json"
[[ ! -e $tmp/stapled ]]
result_code=0
notarize input.zip app "$tmp/result.json"
[[ -e $tmp/stapled ]]
# A pre-existing ticket must not conceal a failed stapler invocation.
staple_code=1
reject notarize input.zip app "$tmp/result.json"
echo 'PASS missing signing configuration, pinned build number and simulated notarization outcomes'
