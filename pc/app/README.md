# yume-app

The yumeVR window. Starting it starts the server too, so this is the one program to run.

```
yume-app [software] [pretend-trackers]
```

`software` means the same as for `yume-server`: encode on the processor. Use it with `yume-mock`.
`pretend-trackers` also means the same: three pretend body trackers, shown next to the controllers.
Without it the window reads real Vive trackers, if the program `yume-lighthouse` is next to it
(`pc/lighthouse/README.md`).

- **Connect your HMD** shows while no HMD is connected, with this PC's address in case the HMD
  does not list this PC.
- **Ready** shows the HMD's name and a tile for the HMD, each controller and each body tracker,
  with its battery. There is one icon for each kind of device and no names. A device that is not
  tracked has a dim outlined icon and says "off". At the bottom is a line about video, sound, the
  mic and running games.
- **Type the PIN from your HMD** shows when an HMD asks to pair: type the PIN the HMD shows.
- The ☰ menu opens the tracker and plugin screens and exits. "Only paired HMDs" switches on and
  off whether an HMD that never paired may connect, and "Forget paired HMDs" removes every key.
- **Pair tracker** only explains that Vive trackers are not supported yet (#36).
- **Plugins** lists the programs in `~/.config/yumevr/plugins` and says whether each is on, off,
  stopped or not answering. Click one to switch it on or off. See `docs/plugins.md`.

The server runs in a second thread (`server_thread.rs`) and hands a `Report` to the window five
times a second. The window is drawn with `egui`: every screen is in `screens.rs`, drawn at fixed
places to match the design, with colors and fonts from `look.rs`.

It is a small window with square corners, 480 by 264, laid out like SteamVR's status window. The
colors and the font are those of the menu in the HMD, from the yumeVR design sheet, and `look.rs`
holds them under the sheet's names. Unlike the HMD's menu there is no panel inside the window:
everything sits on the window's own dark color, and only the device tiles are lighter.

The font is Figtree, in `fonts/`, under the licence in `fonts/OFL.txt`. The icons are six of
Google's Material Symbols, cut out into two small font files, one outlined and one filled, under
the licence in `fonts/LICENSE-MaterialSymbols.txt`. `icons.rs` names the letter of each icon.
