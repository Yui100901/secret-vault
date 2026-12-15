#!/bin/bash
# Verification only. Never launches the application or touches the user's vault.
set -euo pipefail
[[ $# == 2 ]] || { echo 'Usage: verify-release.sh <package-directory> <version>' >&2; exit 2; }
source "$(dirname "$0")/signing.sh"
verify_release "$1" "$2"
