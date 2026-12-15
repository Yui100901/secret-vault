#!/usr/bin/env bash
# Build the known v0.2.0 core with its own lockfile. Test only the synthetic
# vault created in this isolated directory. Do not accept user files or refs.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
baseline=bc51f2143c4ecbbdf6eebb13a493acac533a6c79
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/old" "$work/new" "$work/data"
export SV_COMPAT_DIR="$work/data"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
git archive "$baseline" Cargo.toml Cargo.lock crates/vault-core | tar -xf - -C "$work/old"
cp Cargo.toml Cargo.lock "$work/new/"
mkdir "$work/new/crates"
cp -R crates/vault-core "$work/new/crates/"
cp scripts/compatibility/create.rs "$work/old/crates/vault-core/tests/legacy_create.rs"
cp scripts/compatibility/open.rs "$work/new/crates/vault-core/tests/legacy_open.rs"
echo "Testing compatibility with $baseline (v0.2.0)"
cargo test --locked --manifest-path "$work/old/Cargo.toml" -p vault-core --test legacy_create -- --nocapture
cargo test --locked --manifest-path "$work/new/Cargo.toml" -p vault-core --test legacy_open -- --nocapture
