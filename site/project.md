# Mouse Friends — project guide

Mouse Friends adds little animated companions to your cursor on KDE Plasma Wayland. You can set how closely they follow, send up to five into orbit, or add jointed spider legs to your main pointer. This is the plain-text companion to the [Mouse Friends website](https://theabsoluteinterface.github.io/mouse-friends/).

## Compatibility and installation

- Tested on **Arch Linux with KDE Plasma 6 on Wayland**, XWayland, and systemd user services. Other setups have not been verified; GNOME, X11-only sessions, macOS, and Windows are not supported.
- This is a **source preview**, not a portable binary download. The native module must be built against the user's KWin version. See the [installation guide](https://github.com/TheAbsoluteInterface/mouse-friends/blob/main/docs/INSTALL.md) for prerequisites and steps.
- The app does not use AI at runtime. Some setups may need substantial AI-assisted calibration and manual tuning; there is no automatic calibration tool in the app.

## What can I do with it?

- **Orbit companions:** Pick a style such as Honey Bee, Moon Moth, or Mint Glider. Customize position, glide, wings, color, size, and orbit. [See it in motion](https://theabsoluteinterface.github.io/mouse-friends/#orbit-demo).
- **Use spider legs on their own:** Open **Spider legs**, turn on **Spider mode**, and turn off **Show companion**. The legs and companion are independent. [See the walking cursor](https://theabsoluteinterface.github.io/mouse-friends/#spider-demo).
- **Add a resting place:** In the current source, **Sofa only** is the toolbar furniture mode. Select **Mansion mode** for the interactive mansion, which can appear to the right of a YouTube video in Theater mode in Firefox. It needs sufficient room and KWin's screen-capture authorization.

## Price and source

Mouse Friends is free. Donations through [GitHub Sponsors](https://github.com/sponsors/TheAbsoluteInterface) are optional and do not unlock features. The app, art, and website are MIT-licensed; the KWin module is GPL-2.0-or-later. See the [source repository](https://github.com/TheAbsoluteInterface/mouse-friends) and [releases](https://github.com/TheAbsoluteInterface/mouse-friends/releases).

*Field note 00: Honey Bee can orbit, but it still hasn't learned to make honey.*
