#!/usr/bin/env bash
# Sign an already-tested package or verify its detached release manifest.
set +x
set -euo pipefail
umask 077
fail() { echo "$1" >&2; exit 1; }
[[ $# == 2 && ($1 == sign || $1 == verify) ]] || fail 'Usage: manifest.sh sign|verify /path/to/Secret-Vault-<version>-linux-amd64.deb'
mode=$1
root=$(cd "$(dirname "$0")/../.." && pwd -P)
name=$(basename -- "$2")
[[ $name =~ ^Secret-Vault-([0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?)-linux-amd64\.deb$ ]] || fail 'Unexpected DEB filename.'
version=${BASH_REMATCH[1]}
cd "$(dirname -- "$2")"
[[ -s $name && -f $name && ! -L $name ]] || fail 'Expected a regular DEB file.'
manifest=$name.sha256
sig=$manifest.sig
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The pinned SHA-256 is over the DER SubjectPublicKeyInfo, not PEM line endings.
[[ ${SV_DEB_PUBLIC_KEY:-} == /* && ${SV_DEB_KEY_SHA256:-} =~ ^[a-f0-9]{64}$ ]] ||
  fail 'Set SV_DEB_PUBLIC_KEY (absolute path) and the trusted SV_DEB_KEY_SHA256.'
openssl pkey -pubin -in "$SV_DEB_PUBLIC_KEY" -outform DER -out "$work/key.der"
[[ $(sha256sum "$work/key.der" | cut -d' ' -f1) == "$SV_DEB_KEY_SHA256" ]] || fail 'Wrong public key.'
[[ $(openssl pkey -pubin -inform DER -in "$work/key.der" -text -noout | sed -n '1p') == 'ED25519 Public-Key:' ]] ||
  fail 'Expected an Ed25519 public key.'

verify() {
  [[ -s $1 && -f $1 && ! -L $1 && -s $2 && -f $2 && ! -L $2 ]] || fail 'Missing manifest or signature.'
  openssl pkeyutl -verify -pubin -keyform DER -inkey "$work/key.der" -rawin -in "$1" -sigfile "$2"
  # Never follow filenames in a supplied manifest. Require exactly this one entry.
  sha256sum -- "$name" > "$work/computed"
  cmp -s "$work/computed" "$1" || fail 'DEB digest or manifest filename mismatch.'
  [[ $(dpkg-deb -f "$name" Package) == secret-vault &&
     $(dpkg-deb -f "$name" Architecture) == amd64 &&
     $(dpkg-deb -f "$name" Version) == "${version/-/\~}" ]] || fail 'Unexpected DEB metadata.'
}

if [[ $mode == sign ]]; then
  [[ ${SV_DEB_SIGNING_KEY:-} == /* && -f $SV_DEB_SIGNING_KEY && -O $SV_DEB_SIGNING_KEY &&
     ! -L $SV_DEB_SIGNING_KEY && $(realpath "$SV_DEB_SIGNING_KEY") != "$root/"* &&
     $(stat -c %a "$SV_DEB_SIGNING_KEY") =~ ^[46]00$ ]] ||
    fail 'Use a private owner-only signing key outside the repository.'
  [[ ! -e $sig && ! -L $sig && ! -e $manifest && ! -L $manifest ]] || fail 'Refusing to replace a manifest or signature.'
  sha256sum -- "$name" > "$work/payload"
  [[ ${SV_DEB_SHA256:-} =~ ^[a-f0-9]{64}$ && $(cut -d' ' -f1 "$work/payload") == "$SV_DEB_SHA256" ]] ||
    fail 'The DEB does not match the reviewed candidate digest.'
  openssl pkeyutl -sign -inkey "$SV_DEB_SIGNING_KEY" -rawin -in "$work/payload" -out "$work/signature"
  verify "$work/payload" "$work/signature"
  mv "$work/payload" "$manifest"
  mv "$work/signature" "$sig"
else
  verify "$manifest" "$sig"
fi
printf 'PASS %s · Ed25519 key SHA-256 %s\n' "$name" "$SV_DEB_KEY_SHA256"
