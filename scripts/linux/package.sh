#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $(uname -s) == Linux && $(dpkg --print-architecture) == amd64 ]]
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
[[ $version == "$(node -p 'require("./package.json").version')" ]]
[[ $version == "$(awk -F'"' '/^version = / { print $2; exit }' src-tauri/Cargo.toml)" ]]
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/src-tauri/target}"
export CARGO_TARGET_DIR="$(realpath -m "$CARGO_TARGET_DIR")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
out="$PWD/artifacts/linux/$version"
mkdir -p "$out"

build() {
  local tag=$1 dest=$2
  shift 2
  local raw="$CARGO_TARGET_DIR/release/bundle/deb/Secret Vault_${tag}_amd64.deb"
  rm -f "$raw"
  pnpm tauri build --bundles deb "$@" -- --locked
  local stage="$work/$tag"
  dpkg-deb --raw-extract "$raw" "$stage"
  # Debian orders '-' as a package revision. A prerelease must sort below its final version.
  local deb_version="${tag/-/\~}"
  sed -i "s/^Version:.*/Version: $deb_version/" "$stage/DEBIAN/control"
  local menu="$stage/usr/share/applications"
  mv "$menu/Secret Vault.desktop" "$menu/com.yui100901.secretvault.desktop"
  desktop-file-validate "$menu/com.yui100901.secretvault.desktop"
  (cd "$stage" && find usr -type f -print0 | LC_ALL=C sort -z | xargs -0 md5sum > DEBIAN/md5sums)
  dpkg-deb --root-owner-group --build "$stage" "$dest"
  [[ $(dpkg-deb -f "$dest" Package) == secret-vault ]]
  [[ $(dpkg-deb -f "$dest" Architecture) == amd64 ]]
  [[ $(dpkg-deb -f "$dest" Version) == "$deb_version" ]]
  dpkg-deb -f "$dest" Depends | grep -F libwebkit2gtk-4.1-0
  dpkg-deb -f "$dest" Depends | grep -F libgtk-3-0
}

if [[ ${1:-} == --with-baseline ]]; then
  mkdir -p "$CARGO_TARGET_DIR/installer-test"
  build 0.0.0 "$CARGO_TARGET_DIR/installer-test/baseline.deb" --config '{"version":"0.0.0"}'
fi
name="Secret-Vault-$version-linux-amd64.deb"
build "$version" "$out/$name"
(cd "$out" && sha256sum "$name" | tee "$name.sha256")
if [[ -n ${GITHUB_OUTPUT:-} ]]; then
  echo "version=$version" >> "$GITHUB_OUTPUT"
  echo "checksum=$(cat "$out/$name.sha256")" >> "$GITHUB_OUTPUT"
fi
