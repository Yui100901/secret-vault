#!/usr/bin/env bash
# Installation is intentionally restricted to disposable hosted machines.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${SV_TEST_RUNNER:-} == github-hosted && $EUID -ne 0 ]]
cd "$(dirname "$0")/../.."
if dpkg-query -W secret-vault >/dev/null 2>&1; then
  echo 'This check requires an unused installation.' >&2
  exit 1
fi
version=$(node -p 'require("./src-tauri/tauri.conf.json").version')
dir="$PWD/artifacts/linux/$version"
name="Secret-Vault-$version-linux-amd64.deb"
[[ $# -eq 0 || ( $# -eq 1 && $1 == --release ) ]] || exit 2
if [[ ${1:-} == --release ]]; then
  dir="$PWD/artifacts/linux-release/$version"
  bash scripts/linux/manifest.sh verify "$dir/$name"
else
  (cd "$dir" && sha256sum --check "$name.sha256")
fi
setup="$dir/$name"
base=$(mktemp -d /tmp/sv-check.XXXXXXXX)
trap 'sudo rm -rf "$base"' EXIT
chmod 755 "$base"
cp src-tauri/target/installer-test/baseline.deb "$base/old.deb"
cp "$setup" "$base/new.deb"
mkdir -m 755 "$base/data" "$base/other" "$base/work"
sudo chown nobody "$base/other"
app_id=com.yui100901.secretvault
database="$base/data/$app_id/vault.sqlite3"
desktop="/usr/share/applications/$app_id.desktop"
digest() { sha256sum "$1" | cut -d' ' -f1; }
test_vault() {
  SV_TEST_DATABASE="$database" SV_TEST_PHASE="$1" \
    cargo test --locked -p vault-core --test platform installed_vault -- --ignored --exact
}
install_deb() {
  sudo apt-get install -y --no-install-recommends "$1"
  test "$(dpkg-query -W -f='${Version}' secret-vault)" = "$(dpkg-deb -f "$1" Version)"
  test -x /usr/bin/secret-vault
  test -s /usr/share/icons/hicolor/128x128/apps/secret-vault.png
  desktop-file-validate "$desktop"
  grep -q '^Exec=secret-vault' "$desktop"
  grep -q '^Icon=secret-vault$' "$desktop"
}
launch() {
  local data=$1 backend=$2
  local -a as_user=()
  if [[ "$data" == "$base/other" ]]; then as_user=(sudo -u nobody); fi
  local script="$PWD/scripts/linux/launch.sh"
  cp "$script" "$base/launch.sh"
  (cd "$base/work" && "${as_user[@]}" env -i PATH=/usr/bin:/bin LANG=C.UTF-8 \
    HOME="$data" XDG_DATA_HOME="$data" GDK_BACKEND="$backend" \
    dbus-run-session -- bash "$base/launch.sh")
  test -s "$data/$app_id/vault.sqlite3" || sudo test -s "$data/$app_id/vault.sqlite3"
  test ! -e "$base/work/vault.sqlite3"
}

install_deb "$base/old.deb"
launch "$base/data" x11
test "$(stat -c %a "$(dirname "$database")")" = 700
test_vault create
sudo -u nobody test ! -r "$database"
launch "$base/other" x11
test "$(sudo stat -c %U "$base/other/$app_id/vault.sqlite3")" = nobody
echo 'PASS distinct application data and access restrictions for two users'
before=$(digest "$database")
install_deb "$base/new.deb"
test "$(digest "$database")" = "$before"
launch "$base/data" wayland
test_vault verify
echo 'PASS package upgrade and reopened vault'
before=$(digest "$database")
sudo apt-get purge -y secret-vault
test ! -e /usr/bin/secret-vault && test ! -e "$desktop"
test "$(digest "$database")" = "$before"
echo 'PASS uninstall retained the encrypted database'
