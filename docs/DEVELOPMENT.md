# Development map

Mouse Friends started as the Rust version of Bee Cursor Experimental. This repository is a cleaned-up copy of that runtime, not the Assembly experiment or the older Python prototype. Only Rust crates, their build-time vector assets, and the KWin bindings are needed to build it.

| Area | Start here |
| --- | --- |
| Daemon, CLI, tray, companion composition | `crates/mouse-friends/src/{main,tray,cursor,graphics,solar}.rs` |
| Desktop and screen capture integration | `crates/mouse-friends/src/{desktop,x11,theme}.rs` |
| Rest, cozy furniture, mansion, and play | `crates/mouse-friends/src/home.rs`, `crates/mouse-friends-art/` |
| Settings and appearance presets | `crates/mouse-friends-settings/src/{main,look,render_checks}.rs` |
| Settings schema, motion, gait and detection | `crates/mouse-friends-core/` |
| XWayland transparent rendering and timed orbit | `crates/mouse-friends-overlay/` |
| KWin module, private KDE C++ interface and cursor control | `crates/mouse-friends-kwin/` |
| Desktop installation and public site | `scripts/install.sh`, `packaging/`, `site/` |

Run `cargo test --locked --workspace` for Rust tests and `./build.sh` for a complete native build. The build script does not stop or restart any service. It places the app, settings executable, and plugin together in `target/release/`. The settings UI can be rendered without opening a window. Demo renders always use defaults and never contact the daemon or load a user profile:

```sh
work=$(mktemp -d)
target/release/mouse-friends-settings --render-checks "$work"
```

The daemon supplies local state over a Unix socket in `XDG_RUNTIME_DIR`. The daemon may inspect window metadata and, in mansion mode, bounded browser pixels through KDE. No telemetry or payment processing is included. Don't publish raw state, preferences from a user profile, or desktop screenshots without review.

Most of the source is MIT. The KWin module, including its C++ bindings, is GPL-2.0-or-later. Do not copy private KWin headers, build outputs, or other machine-local files into the source tree.
