# Mouse Friends

**Animated cursor companions for KDE Plasma Wayland.** Give your pointer a little company, send friends into orbit, or make your own cursor walk on spider legs.

[Website](https://theabsoluteinterface.github.io/mouse-friends/) · [Source preview 3](https://github.com/TheAbsoluteInterface/mouse-friends/releases/tag/v0.3.0-preview.3) · [Install](docs/INSTALL.md) · [Support the project](https://theabsoluteinterface.github.io/mouse-friends/support.html)

| Companions in orbit | Spider legs in motion |
| --- | --- |
| [![Two yellow Mouse Friends companions orbiting the pointer](assets/orbit-demo.gif)](https://theabsoluteinterface.github.io/mouse-friends/#orbit-demo) | [![A purple pointer walking on articulated spider legs](assets/spider-demo.gif)](https://theabsoluteinterface.github.io/mouse-friends/#spider-demo) |

## What you can do

- **Pick a companion style.** Start with Honey Bee, Moon Moth, Mint Glider, or another preset, then set your own colors, wings, body stripes, size, and opacity. Styles all use your pointer's familiar shape.
- **Make it move.** Tune the follow distance and glide, or orbit with up to five companions.
- **Walk on spider legs.** Customize the leg joints, bend, span, and motion separately. Turn off **Show companion** while leaving **Spider mode** on to use just the legs.
- **Give your friends a place to rest.** Choose **Sofa only** for a toolbar resting place without the mansion, or tuck into bed and start a pillow fight. In Firefox, the interactive mansion appears in the space to the right of a YouTube video in Theater mode, when the layout leaves enough room and KWin permits screen capture.

## Get started

This is a **source preview** for Linux with **KDE Plasma 6 on Wayland, XWayland, and systemd user services**. The KWin plugin must be built against your running KWin version. See [installation and compatibility](docs/INSTALL.md) before building, or read the [common questions](https://theabsoluteinterface.github.io/mouse-friends/guide.html). GNOME, X11-only sessions, Windows, and macOS are not supported.

If you're coming from **Bee Cursor Experimental**, Mouse Friends uses a separate install and separate settings. Switch between them rather than running both at once; see [switching and recovery](docs/INSTALL.md#switching-from-bee-cursor-experimental).

## Contribute or donate

Bug reports and contributions are welcome. Include your distro, Plasma/KWin versions, and steps to reproduce; remove usernames, hostnames, home paths, and window titles from logs or screenshots before sharing. Don’t post the full daemon state file. See the [project map](docs/DEVELOPMENT.md) for where to start.

Mouse Friends is free to use. If you enjoy it and would like to help fund development, you can [donate through GitHub Sponsors](https://github.com/sponsors/TheAbsoluteInterface). The **Donate** button in Settings opens the [donation page](https://theabsoluteinterface.github.io/mouse-friends/support.html), where you can continue to GitHub Sponsors. Donations are optional and don't unlock features.

The app, artwork, and site are [MIT-licensed](LICENSE). The [KWin module](crates/mouse-friends-kwin) is [GPL-2.0-or-later](LICENSES/GPL-2.0-or-later.txt). Dependencies retain their own licenses.
