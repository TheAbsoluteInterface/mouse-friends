# Set up Mouse Friends · Preview 6

Use this with a human or an AI assistant. No model, account or API key is required by Mouse Friends. A chat-only assistant can explain steps but cannot operate your desktop. If it can’t read this page, paste the relevant section yourself.

> Help me set up Mouse Friends using https://theabsoluteinterface.github.io/mouse-friends/setup.md. Check my desktop first, explain the supported features, and ask before making changes. Stop if incompatible. Help me test it and show me how to undo it.

## 1. Match the desktop before downloading

Ask for the OS and, on Linux, the desktop and session type. If working locally with permission, inspect only those facts. On Linux, `printf '%s / %s / %s\n' "$XDG_CURRENT_DESKTOP" "$KDE_SESSION_VERSION" "$XDG_SESSION_TYPE"` is enough to choose a path. Use a terminal in the actual graphical session, not SSH, WSL or a container.

- **Linux, KDE Plasma 6 Wayland:** choose the full edition. It needs KWin, XWayland, D-Bus and systemd user services. Tested on Arch-based Linux. Other KDE distributions and KWin versions need local verification.
- **Windows, macOS, or Linux with composited X11:** offer the experimental Portable edition only. It has one to five orbiting friends, single follow, and optional spider legs on a transparent overlay. The pointer itself stays unchanged. No KWin, mansion, furniture, tray, saved preferences or login startup. The website recordings show the full edition. Native build tests are not confirmation of desktop behavior.
- **Other Wayland desktops (including GNOME Wayland), phones, tablets and unsupported sessions:** stop. Do not fake a session, change desktops, or weaken permissions. Link to the [demos](https://theabsoluteinterface.github.io/mouse-friends/#motion) instead.

Explain which path applies and what will change. Ask before downloading, installing dependencies, running code or changing an existing install. Never run Mouse Friends as administrator/root. Do not disable OS protections, change the cursor theme manually or enable autostart. Use only the [official repository](https://github.com/TheAbsoluteInterface/mouse-friends) and the pinned release below. Never upload environment dumps, screenshots, raw logs, personal paths, settings or state files.

## 2. Full KDE edition

Review [build requirements](https://github.com/TheAbsoluteInterface/mouse-friends/blob/v0.3.0-preview.6/docs/INSTALL.md). Check for an existing installation first. If already installed, offer to open Settings rather than replacing it. Otherwise use a fresh folder:

```sh
git clone --depth 1 --branch v0.3.0-preview.6 https://github.com/TheAbsoluteInterface/mouse-friends.git
cd mouse-friends
./scripts/install.sh --check
```

Run each line only if the previous one succeeds. The check configures CMake in temporary storage. It does not install anything, stop services or load a plugin. On failure, explain the missing requirement and propose the smallest fix for the user's distro. Do not guess package names or proceed after a failed check. The compiler and installed KWin version still need to agree.

After approval, `./scripts/install.sh` builds and installs for the current user. Open `~/.local/bin/mouse-friends settings`. Verify a companion follows, then try **Motion & orbit**. In **Spider legs**, try **Spider mode** on with **Show companion** off. Stop with `~/.local/bin/mouse-friends stop`. For removal follow [Uninstall](https://github.com/TheAbsoluteInterface/mouse-friends/blob/v0.3.0-preview.6/docs/INSTALL.md#uninstall). Preserve preferences unless asked.

## 3. Portable edition

Use a recent stable [Rust toolchain](https://rustup.rs/) with Cargo and a native linker. Windows needs the MSVC C++ build tools and Windows SDK; macOS needs Xcode Command Line Tools; Linux needs a C compiler, pkg-config, X11, xkbcommon, a compositor and working OpenGL. Review missing tools first. Stop if the computer already has a `mouse-friends-portable` executable; do not force an overwrite.

Run this as one line in PowerShell or a terminal, after approval. Cargo downloads the official source and locked dependencies and compiles them. The first build may take several minutes. It installs one executable in Cargo’s bin directory, not a background service.

```sh
cargo install --locked --git https://github.com/TheAbsoluteInterface/mouse-friends.git --tag v0.3.0-preview.6 mouse-friends-portable
```

Launch `mouse-friends-portable` from the terminal. Select **Test for 10 seconds**. Move over a harmless window, click it and check that the background is transparent and the companion stays aligned. Test every monitor used. Try **Spider legs** independently. Only select **Run until closed** if the test succeeds. If the overlay blocks clicks, wait for the trial to expire. If it is opaque, drifts, or fails to move, stop rather than changing OS security settings. Closing the controls ends the session. Uninstall with `cargo uninstall mouse-friends-portable`.

## 4. Report the outcome

Distinguish installed, launched and visually verified. Ask the person to confirm what they see. If something fails, record only the edition, general platform, failed step and a redacted error if volunteered. No feedback is sent automatically.
