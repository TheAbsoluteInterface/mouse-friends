# Install Mouse Friends

Mouse Friends is a source preview. The app logic is Rust; a small C++/Qt layer links the Rust platform module directly to KWin. Build on the machine that will run it. Tested on Arch Linux with KDE Plasma 6 on Wayland and XWayland. Other setups have not been verified.

## Requirements

- KDE Plasma 6 on Wayland, XWayland, D-Bus and a running systemd user manager.
- Recent stable Rust and Cargo, CMake 3.20+, a C++23 compiler, `pkg-config`, and Python 3 for installation.
- KWin headers and shared library matching your compositor, Qt 6 development files including Core, Gui, Widgets, D-Bus, QML and Quick, and KF6 Config, CoreAddons, WindowSystem and GlobalAccel development files. KWin's private headers may additionally need Wayland, Vulkan and other graphics development headers. On Arch, the primary packages are `kwin`, `qt6-base`, `qt6-declarative`, `kconfig`, `kcoreaddons`, `kwindowsystem`, `kglobalaccel`, `xorg-xwayland`, `vulkan-headers`, `libxkbcommon`, `base-devel`, `cmake`, and `python`.

## Build and install

From your KDE graphical session, as your regular user:

```sh
git clone https://github.com/TheAbsoluteInterface/mouse-friends.git
cd mouse-friends
./scripts/install.sh
```

The installer does not run the app or enable autostart. To launch it, open **Mouse Friends** from the application launcher or run `~/.local/bin/mouse-friends settings`. Choose **Desktop → Start automatically when I log in** if you want autostart. `~/.local/bin/mouse-friends --help` lists other commands.

The first Settings launch opens a compatibility and calibration notice. Use **Don't show again** to hide it on later launches, or open it anytime from **General**. Mouse Friends does not use AI at runtime.

For a walking cursor without a companion, open **Spider legs**, turn on **Spider mode**, and turn off **Show companion**.

The app uses `~/.local/bin/mouse-friends`, `${XDG_DATA_HOME:-$HOME/.local/share}/mouse-friends/`, the `mouse-friends.service` user unit, and `${XDG_CONFIG_HOME:-$HOME/.config}/mouse-friends/settings.json`. To update the install, stop Mouse Friends, update the source, and rerun the installer. Rebuild after any KWin update that changes its plugin ABI. If Qt is installed in a nonstandard location, invoke the installer with `MOUSE_FRIENDS_KWIN_PLUGIN_DIR` set to KWin's full `…/qt6/plugins/kwin/plugins` directory.

## Switching from Bee Cursor Experimental

The old program and its preferences are not migrated or overwritten. Both programs control the same desktop pointer, so **run only one at a time**.

```sh
# Switch to Mouse Friends for this session:
systemctl --user stop bee-cursor.service
~/.local/bin/mouse-friends settings

# Switch back:
~/.local/bin/mouse-friends stop
systemctl --user start bee-cursor.service
```

If switching permanently, disable the old program's autostart before enabling the new one's. The old settings and saved arrangement remain where they were. If you want to import the old preferences manually, stop Mouse Friends first, copy the JSON to the new settings path, and remove the internal `spider_previous_theme` field before starting.

## Compatibility and troubleshooting

- **Settings won't open:** `journalctl --user -u mouse-friends.service -n 50` shows startup errors. Check that you logged in to Plasma **Wayland**, XWayland is available, and the native module built and installed successfully.
- **KWin cannot load the module:** log in to the newest KWin after updating your system, then rebuild and reinstall. A native module built for one KWin version isn't a portable Linux binary.
- **The mansion doesn't appear:** open YouTube in Firefox, choose Theater mode, and select **Resting place → Home → Mansion mode**. The mansion appears to the right of the video when there’s enough space. KDE’s `ScreenShot2` authorization is also required. Frames are inspected locally; if KDE denies access, the mansion stays hidden. Other features don't need screen capture. Do not weaken your compositor's capture policy to work around it.
- **Need your usual pointer back?** Run `~/.local/bin/mouse-friends stop` or use the tray or launcher action to stop the app. If the desktop session itself crashed, check your cursor theme in Plasma System Settings.

## Uninstall

```sh
systemctl --user disable --now mouse-friends.service
mf_data="${XDG_DATA_HOME:-$HOME/.local/share}"
mf_config="${XDG_CONFIG_HOME:-$HOME/.config}"
rm -f ~/.local/bin/mouse-friends "$mf_config/systemd/user/mouse-friends.service" \
  "$mf_data/applications/local.mouse-friends.desktop" \
  "$mf_data/icons/hicolor/scalable/apps/mouse-friends.svg"
rm -rf -- "$mf_data/mouse-friends"
systemctl --user daemon-reload
```

This keeps your Mouse Friends preferences. To delete them too, remove the `mouse-friends` subdirectory of your XDG config directory. The Bee Cursor Experimental files are unrelated.
