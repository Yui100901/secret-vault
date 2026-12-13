#!/usr/bin/env bash
# One ephemeral display per job. Never interact with a developer's desktop or data.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${SV_TEST_RUNNER:-} == github-hosted && $EUID -ne 0 ]]
[[ ${GDK_BACKEND:-} == x11 || ${GDK_BACKEND:-} == wayland ]]
export HOME
HOME=$(mktemp -d "$RUNNER_TEMP/linux-ui.XXXXXXXX")
export XDG_RUNTIME_DIR="$HOME/run" XDG_DATA_HOME="$HOME/data" XDG_CONFIG_HOME="$HOME/config"
mkdir -m 700 "$XDG_RUNTIME_DIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME"
export LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 GSETTINGS_BACKEND=memory
export GTK_USE_PORTAL=0 LANG=C.UTF-8
unset DISPLAY WAYLAND_DISPLAY
if [[ $GDK_BACKEND == x11 ]]; then
  exec dbus-run-session -- xvfb-run -a -s '-screen 0 1366x900x24' bash -ec '
    openbox >/dev/null 2>&1 &
    python3 -u scripts/linux/ui.py'
fi
# Use the GTK chooser directly on a compositor with no physical keyboard.
cc -Wall -Wextra -Werror -shared -fPIC scripts/linux/chooser.c -o "$HOME/chooser.so" $(pkg-config --cflags --libs gtk+-3.0)
export GSETTINGS_BACKEND=keyfile
gsettings set org.gtk.Settings.FileChooser startup-mode cwd
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman
printf '%s\n' 'xwayland disable' 'output * resolution 1366x900' 'for_window [app_id="zenity"] floating enable' > "$HOME/sway.conf"
exec dbus-run-session -- bash -ec '
  sway --config "$HOME/sway.conf" &
  compositor=$!
  trap "kill $compositor || true" EXIT
  for _ in {1..100}; do
    for socket in "$XDG_RUNTIME_DIR"/wayland-*; do
      if [[ -S $socket ]]; then
        export WAYLAND_DISPLAY=${socket##*/}
        # A headless compositor has no physical input. Keep a keyboard attached
        # across file dialogs so GTK sees a stable seat.
        wtype -M shift -m shift -s 300000 &
        keyboard=$!
        trap "kill $keyboard $compositor 2>/dev/null || true" EXIT
        sleep 1
        python3 -u scripts/linux/ui.py
        exit
      fi
    done
    sleep .1
  done
  exit 1'
