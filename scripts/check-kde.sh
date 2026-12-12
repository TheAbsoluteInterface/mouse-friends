#!/usr/bin/env bash
# Local preflight only. Do not dump the session environment or full CMake logs.
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
fail() { printf 'Not ready: %s\n' "$1" >&2; exit 1; }
[[ $(uname -s) == Linux ]] || fail 'KDE edition needs Linux. See the Portable preview for Windows or macOS.'
(( EUID != 0 )) || fail 'Run as your desktop user, not root.'
[[ ${XDG_SESSION_TYPE:-} == wayland && -n ${WAYLAND_DISPLAY:-} ]] || fail 'Use a Plasma 6 Wayland desktop session. For composited X11 see Portable.'
[[ :${XDG_CURRENT_DESKTOP:-}: == *:KDE:* && ${KDE_SESSION_VERSION:-} == 6 ]] || fail 'The full edition needs KDE Plasma 6. Other Wayland desktops are not supported.'
[[ -n ${DISPLAY:-} && -n ${XDG_RUNTIME_DIR:-} && -d ${XDG_RUNTIME_DIR:-} ]] || fail 'Use a graphical session with XWayland and a user runtime directory.'
missing=()
for tool in systemctl busctl python3; do
    command -v "$tool" >/dev/null || missing+=("$tool")
done
if [[ ${1:-} != --skip-build ]]; then
    for tool in rustc cargo cmake pkg-config; do
        command -v "$tool" >/dev/null || missing+=("$tool")
    done
fi
(( ${#missing[@]} == 0 )) || fail "Missing tools: ${missing[*]}. See docs/INSTALL.md."
systemctl --user show-environment >/dev/null 2>&1 || fail 'The systemd user manager is unavailable.'
[[ $(busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus NameHasOwner s org.kde.KWin 2>/dev/null) == 'b true' ]] || fail 'KWin is not running on the user session bus.'
if systemctl --user is-active --quiet mouse-friends.service; then
    fail 'Mouse Friends is running. Stop it before updating; leave it running if you only need Settings.'
fi
printf 'Desktop: KDE Plasma 6 Wayland with KWin and user services detected.\n'
[[ ${1:-} != --skip-build ]] || exit 0
rustc --version >/dev/null 2>&1 && cargo --version >/dev/null 2>&1 || fail 'Select a recent stable Rust toolchain.'
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
if ! cmake -S "$root/crates/mouse-friends-kwin/bindings" -B "$work" -DCMAKE_BUILD_TYPE=Release -DMOUSE_FRIENDS_CHECK_ONLY=ON >"$work/log" 2>&1; then
    for dep in VULKAN_INCLUDE_DIR KWIN_INCLUDE_DIR KWIN_LIBRARY Qt6 KF6Config KF6CoreAddons KF6WindowSystem KF6GlobalAccel; do
        if grep -Eq "(Could NOT find |Could not find |\")$dep(\"| |$)" "$work/log"; then
            case $dep in
                VULKAN_INCLUDE_DIR) fail 'Missing Vulkan development headers (vulkan-headers on Arch).';;
                KWIN_*) fail 'Install the KWin development files matching your desktop.';;
                *) fail "Check $dep development files and dependencies. See docs/INSTALL.md.";;
            esac
        fi
    done
    fail 'CMake could not configure the native module. Check the C++23 compiler, Qt 6, KF6 and KWin development files in docs/INSTALL.md.'
fi
printf 'Preflight passed. Building will verify the compiler and KWin API. No files installed.\n'
