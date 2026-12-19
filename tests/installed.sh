#!/usr/bin/env bash
# Install a package on a bare system and see that it really works: run it in a
# throwaway container, as root.
#
#   docker run --rm -v "$PWD:/src:ro" debian:13 bash /src/tests/installed.sh /src/dist
set -euo pipefail
dist=$1
fail() { echo "FAIL  $1"; exit 1; }
ok() { echo "ok    $1, at ${SECONDS}s"; }

# First with only what the package itself asks for.
if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends "$dist"/*.deb >/dev/null
  drivers() { apt-get install -y -qq --no-install-recommends mesa-vulkan-drivers xvfb >/dev/null; }
  remove() { apt-get purge -y -qq dysterm >/dev/null; }
else
  dnf install -y -q --setopt=install_weak_deps=False "$dist"/*.rpm >/dev/null
  drivers() { dnf install -y -q --setopt=install_weak_deps=False mesa-vulkan-drivers xorg-x11-server-Xvfb >/dev/null; }
  remove() { dnf remove -y -q dysterm >/dev/null; }
fi
dysterm --version
for f in applications/dysterm.desktop icons/hicolor/scalable/apps/dysterm.svg icons/hicolor/256x256/apps/dysterm.png; do
  [ -s "/usr/share/$f" ] || fail "/usr/share/$f is missing"
done
grep -qs "GNU General Public License" /usr/share/doc/dysterm/copyright /usr/share/licenses/dysterm/copyright ||
  fail "the licence is missing"
# Every library it opens while running has to have come with it.
libraries=$(ldconfig -p)
for lib in X11 X11-xcb Xcursor Xi xkbcommon xkbcommon-x11 wayland-client wayland-egl vulkan EGL; do
  grep -q "lib$lib\.so\.[0-9]" <<<"$libraries" || fail "lib$lib was not installed"
done
ok "installs with what it needs"

drivers
ok "has a graphics driver"
cd "$(mktemp -d)"
export HOME=$PWD SHELL=/bin/sh
dysterm --snapshot shot.png -e echo hello
[ "$(head -c 4 shot.png | tail -c 3)" = PNG ] && [ "$(stat -c %s shot.png)" -gt 200000 ] || fail "the snapshot is empty"
ok "draws"

Xvfb :95 -screen 0 1280x800x24 >/dev/null 2>&1 &
for _ in $(seq 50); do [ -S /tmp/.X11-unix/X95 ] && break; sleep 0.1; done
DISPLAY=:95 timeout 30 dysterm -e sh -c 'sleep 0.5; stty size > size; sleep 0.5' || fail "the window: exit $?"
grep -qE '^[1-9][0-9]* [1-9][0-9]*$' size || fail "the program in the window"
ok "opens a window ($(cat size))"

remove
[ ! -e /usr/bin/dysterm ] || fail "still there after removing it"
ok "removes"
