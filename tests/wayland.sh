#!/usr/bin/env bash
# Open and close the window on Wayland, and on X11 through OpenGL instead of
# Vulkan. Both must run their program and leave cleanly. Needs: weston Xvfb.
#
#   tests/wayland.sh path/to/dysterm
set -uo pipefail
bin=$(realpath "$1")
work=$(mktemp -d)
export HOME=$work XDG_RUNTIME_DIR=$work/run SHELL=/bin/bash
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
mkdir -m 700 "$XDG_RUNTIME_DIR"
failed=0
pids=()
trap 'kill "${pids[@]}" 2>/dev/null; wait 2>/dev/null; rm -rf "$work"' EXIT

# Weston renamed these options in version 12.
case "$(weston --version)" in
  "weston "[0-9].* | "weston 1"[01].*) headless=(--backend=headless-backend.so --use-gl) ;;
  *) headless=(--backend=headless --renderer=gl) ;;
esac
weston "${headless[@]}" --width=1280 --height=800 --socket=dysterm-test >"$work/weston.log" 2>&1 & pids+=($!)
Xvfb :96 -screen 0 1280x800x24 >/dev/null 2>&1 & pids+=($!)
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/dysterm-test" ] && [ -S /tmp/.X11-unix/X96 ] && break; sleep 0.1; done
[ -S "$XDG_RUNTIME_DIR/dysterm-test" ] || { echo "weston did not start"; cat "$work/weston.log"; exit 2; }

try() {
  local name=$1; shift
  env "$@" timeout 20 "$bin" -e sh -c "sleep 0.5; stty size > $work/size; sleep 0.5" 2>"$work/log"
  local status=$?
  if [ $status = 0 ] && grep -qE '^[1-9][0-9]* [1-9][0-9]*$' "$work/size"; then echo "ok    $name ($(cat "$work/size"))"
  else echo "FAIL  $name: exit $status"; cat "$work/log"; failed=1; fi
  rm -f "$work/size"
}
try "wayland" WAYLAND_DISPLAY=dysterm-test
try "wayland, opengl" WAYLAND_DISPLAY=dysterm-test WGPU_BACKEND=gl
try "x11, opengl" DISPLAY=:96 WGPU_BACKEND=gl

if "$bin" 2>"$work/log"; then echo "FAIL  no display: it claimed to work"; failed=1
else echo "ok    no display ($(tail -1 "$work/log"))"; fi
exit $failed
