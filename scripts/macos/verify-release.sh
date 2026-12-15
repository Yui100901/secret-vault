#!/bin/bash
# Verification only. Never launches the application or touches the user's vault.
set -euo pipefail
[[ $# == 2 ]] || { echo 'Usage: verify-release.sh <package-directory> <version>' >&2; exit 2; }
source "$(dirname "$0")/signing.sh"
# Verify the externally reviewed list before interpreting either downloaded container.
[[ $2 =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]
manifest="$1/Secret-Vault-$2-macos-arm64.sha256"
[[ ${SV_MAC_MANIFEST_SHA256:-} =~ ^[a-f0-9]{64}$ && -f $manifest && ! -L $manifest &&
   $(shasum -a 256 < "$manifest" | cut -d' ' -f1) == "$SV_MAC_MANIFEST_SHA256" ]] ||
  { echo 'Expected the reviewed SHA-256 of the signed build checksum list.' >&2; exit 1; }
verify_release "$1" "$2"
