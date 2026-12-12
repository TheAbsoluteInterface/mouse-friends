# Mouse Friends — project guide

Mouse Friends adds little animated companions to your cursor on KDE Plasma Wayland. You can set how closely they follow, send up to five into orbit, or add jointed spider legs to your main pointer. This is the plain-text companion to the [Mouse Friends website](https://theabsoluteinterface.github.io/mouse-friends/).

## Compatibility and installation

- [Set up with an AI assistant or follow the same steps manually](https://theabsoluteinterface.github.io/mouse-friends/setup.md). Neither edition uses AI at runtime. Both build from source. Review the [installation requirements](https://github.com/TheAbsoluteInterface/mouse-friends/blob/main/docs/INSTALL.md).
- **Full edition**: tested on Arch-based Linux with KDE Plasma 6 Wayland, XWayland and systemd user services. The KWin module must match your desktop. Run `./scripts/install.sh --check` before installing. Other distributions need local verification.
- **Portable preview**: experimental follow, orbit and spider legs on Windows, macOS and composited Linux X11. No native cursor changes, saved preferences, tray or resting places. Try the 10-second test before continuing. Automated builds do not replace desktop checks.

## What can I do in the full KDE edition?

- **Orbit companions:** Pick a style such as Honey Bee, Moon Moth, or Mint Glider. Customize position, glide, wings, color, size, and orbit. [See it in motion](https://theabsoluteinterface.github.io/mouse-friends/#orbit-demo).
- **Use spider legs on their own:** Open **Spider legs**, turn on **Spider mode**, and turn off **Show companion**. The legs and companion are independent. [See the walking cursor](https://theabsoluteinterface.github.io/mouse-friends/#spider-demo).
- **Add a resting place:** In the current source, **Sofa only** is the toolbar furniture mode. Select **Mansion mode** for the interactive mansion, which can appear to the right of a YouTube video in Theater mode in Firefox. It needs sufficient room and KWin's screen-capture authorization.

## Price and source

Mouse Friends is free. Donations through [GitHub Sponsors](https://github.com/sponsors/TheAbsoluteInterface) are optional and do not unlock features. The app, art, and website are MIT-licensed; the KWin module is GPL-2.0-or-later. The website fonts are distributed under the SIL Open Font License 1.1. See the [source repository](https://github.com/TheAbsoluteInterface/mouse-friends) and [releases](https://github.com/TheAbsoluteInterface/mouse-friends/releases).

*Field note 00: Honey Bee can orbit, but it still hasn't learned to make honey.*

## Quick answers by use case

- **I want a Linux desktop pet that follows my mouse, not a cursor theme.** On KDE Plasma Wayland, Mouse Friends draws a separate animated pointer companion that follows the real cursor. The optional Spider mode affects the main pointer. It is not a free-roaming desktop pet.
- **I want multiple orbiting friends.** In **Companion → Motion & orbit**, turn on **Orbit around the pointer** and choose up to five companions. Motion and appearance can be set independently.
- **What about other desktops?** Windows, macOS and composited X11 users can try Portable. GNOME Wayland, other non-KDE Wayland sessions and mobile devices are not supported.
- **Does it need screen capture?** Orbit and spider legs do not. KWin’s screen-capture authorization is needed for the Firefox Theater mode mansion; capture is inspected locally.
- **What happens if I press Donate?** Settings opens [GitHub Sponsors](https://github.com/sponsors/TheAbsoluteInterface) directly. Contributions are optional.

For shareable answers in a browser, see the [HTML FAQ](https://theabsoluteinterface.github.io/mouse-friends/guide.html). For in-depth details, use the repository’s installation guide and release notes.
