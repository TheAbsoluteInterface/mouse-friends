# Development map

Mouse Friends builds from the Rust workspace, its packaged vector artwork, and the KWin bindings. The public source is standalone and does not require any existing installation.

| Area | Start here |
| --- | --- |
| Daemon, CLI, tray, companion composition | `crates/mouse-friends/src/{main,tray,cursor,graphics,solar}.rs` |
| Desktop and screen capture integration | `crates/mouse-friends/src/{desktop,x11,theme}.rs` |
| Rest, cozy furniture, mansion, and play | `crates/mouse-friends/src/home.rs`, `crates/mouse-friends-art/` |
| Settings and appearance presets | `crates/mouse-friends-settings/src/{main,look,render_checks}.rs` |
| Settings schema, motion, gait and detection | `crates/mouse-friends-core/` |
| XWayland transparent rendering and timed orbit | `crates/mouse-friends-overlay/` |
| KWin module, private KDE C++ interface and cursor control | `crates/mouse-friends-kwin/` |
| Portable overlay, controls and native pointer APIs | `crates/mouse-friends-portable/src/{main,pointer}.rs` |
| Desktop installation, assistant guide and public site | `scripts/{install,check-kde}.sh`, `packaging/`, `site/setup.md`, `site/` |

For Portable, run `cargo test --locked -p mouse-friends-core -p mouse-friends-portable` and `cargo run --locked -p mouse-friends-portable`. Native CI builds and tests those two crates on Linux, Windows and macOS. It does not verify desktop composition, display scaling, or click-through. Test those with the timed trial. The KDE build excludes Portable.

On Linux, run `cargo test --locked --workspace` for Rust tests and `./build.sh` for a complete native build. The build script does not stop or restart any service. It places the app, settings executable, and plugin together in `target/release/`. The settings UI can be rendered without opening a window. Demo renders always use defaults and never contact the daemon or load a user profile:

```sh
work=$(mktemp -d)
target/release/mouse-friends-settings --render-checks "$work"
```

The daemon supplies local state over a Unix socket in `XDG_RUNTIME_DIR`. The daemon may inspect window metadata and, in mansion mode, bounded browser pixels through KDE. No telemetry or payment processing is included. Don't publish raw state, preferences from a user profile, or desktop screenshots without review.

Most of the source is MIT. The KWin module, including its C++ bindings, is GPL-2.0-or-later. Do not copy private KWin headers, build outputs, or other machine-local files into the source tree.
