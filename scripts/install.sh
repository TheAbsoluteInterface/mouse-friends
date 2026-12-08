#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
if [[ ${EUID} == 0 ]]; then echo 'Run this as your desktop user, not root.' >&2; exit 1; fi
case "${1:-}" in
    '') ;;
    --skip-build) ;;
    *) echo 'Usage: scripts/install.sh [--skip-build]' >&2; exit 2 ;;
esac
if systemctl --user is-active --quiet mouse-friends.service; then
    echo 'Stop Mouse Friends with mouse-friends stop before replacing its plugin.' >&2
    exit 1
fi
# Check the user manager before copying any files (a graphical systemd user session is required).
systemctl --user show-environment >/dev/null
if [[ ${1:-} != --skip-build ]]; then "$root/build.sh"; fi
for file in mouse-friends mouse-friends-settings mouse_friends_platform.so; do
    [[ -f "$root/target/release/$file" ]] || { echo "Missing build output: $file" >&2; exit 1; }
done
data="${XDG_DATA_HOME:-$HOME/.local/share}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
dest="$data/mouse-friends"
bin="$HOME/.local/bin"
units="$config/systemd/user"
# Escape substitutions independently for systemd and the Desktop Entry Exec field.
install -d "$dest" "$bin" "$units" "$data/applications" "$data/icons/hicolor/scalable/apps"
install -m 755 "$root/target/release/mouse-friends" "$root/target/release/mouse-friends-settings" "$dest/"
install -m 644 "$root/target/release/mouse_friends_platform.so" "$dest/"
install -m 644 "$root/assets/mouse-friends.svg" "$data/icons/hicolor/scalable/apps/"
ln -sfn "$dest/mouse-friends" "$bin/mouse-friends"
python3 - "$root" "$dest" "$units" "$data" <<'PY'
import sys
from pathlib import Path

root, dest, units, data = map(Path, sys.argv[1:])
exe = str(dest / 'mouse-friends')
env = str(dest / 'environment')

def systemd(value):
    return '"' + value.replace('\\', '\\\\').replace('"', '\\"').replace('%', '%%') + '"'

def desktop(value):
    value = ''.join('\\' + c if c in '\\"$`' else c for c in value)
    return '"' + value.replace('\\', '\\\\').replace('%', '%%') + '"'

unit = (root / 'packaging/mouse-friends.service.in').read_text()
(units / 'mouse-friends.service').write_text(
    unit.replace('@EXECUTABLE@', ':' + systemd(exe)).replace('@ENVIRONMENT@', env.replace('%', '%%')))
entry = (root / 'packaging/local.mouse-friends.desktop.in').read_text()
(data / 'applications/local.mouse-friends.desktop').write_text(entry.replace('@EXECUTABLE@', desktop(exe)))
PY
plugins=${MOUSE_FRIENDS_KWIN_PLUGIN_DIR:-}
if [[ -z "$plugins" ]]; then
    for qtpaths in qtpaths6 qtpaths-qt6 /usr/lib/qt6/bin/qtpaths; do
        if command -v "$qtpaths" >/dev/null; then
            if path=$("$qtpaths" --plugin-dir 2>/dev/null) && [[ "$path" = /* ]]; then
                plugins="$path/kwin/plugins"
                break
            fi
        fi
    done
fi
if [[ -n "$plugins" ]]; then printf 'MOUSE_FRIENDS_KWIN_PLUGIN_DIR=%s\n' "$plugins" > "$dest/environment"; fi
systemctl --user daemon-reload
printf 'Installed Mouse Friends for this user. Nothing was started or enabled.\nRun %s/mouse-friends settings in Plasma Wayland to get started.\n' "$bin"
