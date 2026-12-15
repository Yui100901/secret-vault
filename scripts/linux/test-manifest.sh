#!/usr/bin/env bash
# Disposable synthetic package only. Never install it or use publisher keys.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
repo="$tmp/project"
version=0.0.0-test.1
name=Secret-Vault-$version-linux-amd64.deb
mkdir -p "$repo/scripts/linux" "$repo/src-tauri" "$repo/artifacts/linux/$version" "$tmp/build/DEBIAN"
cp scripts/linux/{manifest,package}.sh "$repo/scripts/linux"
cd "$repo"
printf '{"version":"%s"}\n' "$version" > package.json
cp package.json src-tauri/tauri.conf.json
printf 'version = "%s"\n' "$version" > src-tauri/Cargo.toml
cat > "$tmp/build/DEBIAN/control" <<'CONTROL'
Package: secret-vault
Version: 0.0.0~test.1
Architecture: amd64
Maintainer: Test <test@example.invalid>
Description: Empty signature verification fixture
CONTROL
deb="artifacts/linux/$version/$name"
signed="artifacts/linux-release/$version/$name"
chmod 755 "$tmp/build/DEBIAN"
dpkg-deb --build --root-owner-group "$tmp/build" "$deb" >/dev/null
export SV_DEB_SIGNING_KEY="$tmp/test.key" SV_DEB_PUBLIC_KEY="$tmp/test.pub"
openssl genpkey -algorithm ED25519 -out "$SV_DEB_SIGNING_KEY"
openssl genpkey -algorithm ED25519 -out "$tmp/other.key"
openssl pkey -in "$SV_DEB_SIGNING_KEY" -pubout -out "$SV_DEB_PUBLIC_KEY"
SV_DEB_KEY_SHA256=$(openssl pkey -pubin -in "$SV_DEB_PUBLIC_KEY" -outform DER | sha256sum | cut -d' ' -f1)
SV_DEB_SHA256=$(sha256sum "$deb" | cut -d' ' -f1)
export SV_DEB_KEY_SHA256 SV_DEB_SHA256

reject() {
  if "$@" >/dev/null 2>&1; then echo 'Unexpected signing or verification success.' >&2; exit 1; fi
}
verify=(bash scripts/linux/manifest.sh verify "$signed")
package=(bash scripts/linux/package.sh --release)
reject env -u SV_DEB_SIGNING_KEY "${package[@]}"
reject env SV_DEB_SHA256="$SV_DEB_KEY_SHA256" "${package[@]}"
reject env SV_DEB_SIGNING_KEY="$tmp/other.key" "${package[@]}"
chmod 644 "$SV_DEB_SIGNING_KEY"
reject "${package[@]}"
chmod 600 "$SV_DEB_SIGNING_KEY"
[[ ! -e $signed ]]
"${package[@]}"
"${verify[@]}"
reject "${package[@]}"
reject env SV_DEB_KEY_SHA256="$SV_DEB_SHA256" "${verify[@]}"
for file in "$signed" "$signed.sha256" "$signed.sha256.sig"; do
  mv "$file" "$tmp/copy"
  reject "${verify[@]}"
  cp "$tmp/copy" "$file"
  printf X >> "$file"
  reject "${verify[@]}"
  mv "$tmp/copy" "$file"
done
# A valid signature by a different publisher must fail even for the same DEB.
openssl pkeyutl -sign -inkey "$tmp/other.key" -rawin -in "$signed.sha256" -out "$signed.sha256.sig"
reject "${verify[@]}"
# Even a correctly signed manifest must identify exactly the intended file.
sha256sum "$deb" >> "$signed.sha256"
openssl pkeyutl -sign -inkey "$SV_DEB_SIGNING_KEY" -rawin -in "$signed.sha256" -out "$signed.sha256.sig"
reject "${verify[@]}"
printf '%s  other.deb\n' "$SV_DEB_SHA256" > "$signed.sha256"
openssl pkeyutl -sign -inkey "$SV_DEB_SIGNING_KEY" -rawin -in "$signed.sha256" -out "$signed.sha256.sig"
reject "${verify[@]}"
# Keep the approved filename and re-sign the exact bytes of a different package.
sed -i 's/^Package: .*/Package: other-package/' "$tmp/build/DEBIAN/control"
dpkg-deb --build --root-owner-group "$tmp/build" "$signed" >/dev/null
(cd "$(dirname "$signed")" && sha256sum "$name" > "$name.sha256")
openssl pkeyutl -sign -inkey "$SV_DEB_SIGNING_KEY" -rawin -in "$signed.sha256" -out "$signed.sha256.sig"
reject "${verify[@]}"
echo 'PASS Linux signing, wrong key, replacement, missing files, tampering, manifest and metadata checks'
