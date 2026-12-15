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
unset SV_MAC_TEAM_ID SV_MAC_IDENTITY SV_MAC_NOTARY_PROFILE SV_MAC_ZIP_SHA256
reject bash scripts/macos/package.sh --release
export SV_MAC_TEAM_ID=ZZZZZZZZZZ
reject bash scripts/macos/package.sh --release
if [[ $(uname -s) == Darwin ]]; then
  version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
  dir="artifacts/macos/$version"
  ditto -x -k "$dir/Secret-Vault-$version-macos-arm64.app.zip" "$tmp/archive"
  bundle="$tmp/archive/Secret Vault.app"
  check_app "$bundle" "$version" test
  reject check_developer_id "$bundle" com.yui100901.secretvault
  reject bash scripts/macos/verify-release.sh "$dir" "$version"
else
  # Local non-Apple check of notary result handling only.
  plutil() { node -p 'JSON.parse(require("fs").readFileSync(process.argv[1])).status' "$4"; }
fi

SV_MAC_NOTARY_PROFILE=synthetic
xcrun() {
  case "$1 $2" in
    'notarytool submit') printf '{"status":"%s"}\n' "$result_status"; return "$result_code" ;;
    'stapler staple') touch "$tmp/stapled" ;;
    'stapler validate') [[ -e "$tmp/stapled" ]] ;;
    *) return 1 ;;
  esac
}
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
echo 'PASS missing signing configuration and simulated notarization outcomes'
