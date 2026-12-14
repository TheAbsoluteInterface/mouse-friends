# Mouse Friends

**Animated cursor companions for your desktop.** Give your pointer a little company, send friends into orbit, or make your own cursor walk on spider legs.

[Website](https://theabsoluteinterface.github.io/mouse-friends/) · [Source preview 6](https://github.com/TheAbsoluteInterface/mouse-friends/releases/tag/v0.3.0-preview.6) · [Install](docs/INSTALL.md) · [Support the project](https://theabsoluteinterface.github.io/mouse-friends/support.html)

## Set up with one prompt

Paste this into your AI assistant, or follow the [same guide yourself](https://theabsoluteinterface.github.io/mouse-friends/setup.md):

> Help me set up Mouse Friends using https://theabsoluteinterface.github.io/mouse-friends/setup.md. Check my desktop first, explain the supported features, and ask before making changes. Stop if incompatible. Help me test it and show me how to undo it.

**Full KDE edition** — Linux with KDE Plasma 6 on Wayland. **Portable preview** — experimental follow, orbit and optional legs on Windows, macOS and composited Linux X11. No AI needed at runtime. The recordings and customization features below show the full edition.

| Companions in orbit | Spider legs in motion |
| --- | --- |
| [![Two yellow Mouse Friends companions orbiting the pointer](assets/orbit-demo.gif)](https://theabsoluteinterface.github.io/mouse-friends/#orbit-demo) | [![A purple pointer walking on articulated spider legs](assets/spider-demo.gif)](https://theabsoluteinterface.github.io/mouse-friends/#spider-demo) |

## What you can do

- **Pick a companion style.** Start with Honey Bee, Moon Moth, Mint Glider, or another preset, then set your own colors, wings, body stripes, size, and opacity. Styles all use your pointer's familiar shape.
- **Make it move.** Tune the follow distance and glide, or orbit with up to five companions.
- **Walk on spider legs.** Customize the leg joints, bend, span, and motion separately. Turn off **Show companion** while leaving **Spider mode** on to use just the legs.
- **Give your friends a place to rest.** Choose **Sofa only** for a toolbar resting place without the mansion, or tuck into bed and start a pillow fight. In Firefox, the interactive mansion appears in the space to the right of a YouTube video in Theater mode, when the layout leaves enough room and KWin permits screen capture.

### Moonflower House · KDE edition on `main`

Visit the fireside lounge, order a treat at the café, or start a movie in the velvet cinema. Try the bookshelf, bath and courtyard fountain to see what changes. The redesigned mansion keeps the same footprint and uses your existing sofa and bed settings.

<p align="center">
  <img src="assets/moonflower-house.webp" width="480" alt="Moonflower House at rest on the left and in use on the right, with a movie playing, a book open, bubbles in the bath and the fountain running.">
</p>

## Get started

Both editions are source previews. [Choose your edition and check prerequisites](docs/INSTALL.md) or read the [FAQ](https://theabsoluteinterface.github.io/mouse-friends/guide.html). The full edition needs KWin development files matching your desktop, XWayland and systemd user services. Portable uses a click-through overlay with a timed trial instead of modifying your cursor. Other Wayland desktops and mobile devices are not supported.

## Contribute or donate

Bug reports and contributions are welcome. Include your distro, Plasma/KWin versions, and steps to reproduce; remove usernames, hostnames, home paths, and window titles from logs or screenshots before sharing. Don’t post the full daemon state file. See the [project map](docs/DEVELOPMENT.md) for where to start.

Mouse Friends is free to use. If you enjoy it and would like to help fund development, you can [donate through GitHub Sponsors](https://github.com/sponsors/TheAbsoluteInterface). The **Donate** button in Settings opens GitHub Sponsors directly. Donations are optional and don't unlock features.

The app, artwork, and site are [MIT-licensed](LICENSE). The [KWin module](crates/mouse-friends-kwin) is [GPL-2.0-or-later](LICENSES/GPL-2.0-or-later.txt). Dependencies retain their own licenses.
