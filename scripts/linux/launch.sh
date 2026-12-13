#!/usr/bin/env bash
# Invoked by smoke.sh with a fresh HOME, private runtime and isolated D-Bus.
set -euo pipefail
export XDG_RUNTIME_DIR="$HOME/run"
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
db="$XDG_DATA_HOME/com.yui100901.secretvault/vault.sqlite3"
if [[ $GDK_BACKEND == x11 ]]; then
  if [[ -z ${DISPLAY:-} ]]; then
    exec xvfb-run -a -s '-screen 0 1366x900x24' bash "$0"
  fi
  gtk-launch com.yui100901.secretvault
  window=$(timeout 30 xdotool search --sync --onlyvisible --name '^Secret Vault$' | head -n1)
  pid=$(xdotool getwindowpid "$window")
else
  export WAYLAND_DISPLAY=wayland-sv
  weston --backend=headless-backend.so --use-pixman --socket="$WAYLAND_DISPLAY" --idle-time=0 &
  compositor=$!
  trap 'kill "$compositor" 2>/dev/null || true' EXIT
  for _ in {1..100}; do
    if [[ -S $XDG_RUNTIME_DIR/$WAYLAND_DISPLAY ]]; then break; fi
    sleep .1
  done
  test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
  /usr/bin/secret-vault &
  pid=$!
fi
for _ in {1..100}; do
  kill -0 "$pid"
  if [[ -s "$db" ]]; then break; fi
  sleep .2
done
test -s "$db"
sleep 3
test "$(readlink "/proc/$pid/exe")" = /usr/bin/secret-vault
echo "PASS $GDK_BACKEND installed application opened its own database"
kill -TERM "$pid"
