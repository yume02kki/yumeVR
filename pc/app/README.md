# yume-app

The yumeVR window. Starting it starts the server too, so this is the one program to run.

```
yume-app [software] [pretend-trackers]
```

`software` means the same as for `yume-server`: encode on the processor. Use it with `yume-mock`.
`pretend-trackers` also means the same: three pretend body trackers, shown next to the controllers.

- **Connect your HMD** shows while no HMD is connected, with this PC's address in case the HMD
  does not list this PC.
- **Ready** shows the HMD's name and a tile for the HMD, each controller and each body tracker,
  with its battery. A device that is not tracked has a dim icon and says "off". Under them is a
  line about video, sound, the mic and running games.
- **Type the PIN from your HMD** shows when an HMD asks to pair: type the PIN the HMD shows.
- The ☰ menu opens the tracker screen and exits. "Only paired headsets" switches on and off
  whether an HMD that never paired may connect, and "Forget paired headsets" removes every key. Rows that say "Not built yet" do nothing.
- **Pair tracker** only explains that Vive trackers are not supported yet (#36).
- **Plugins** lists the programs in `~/.config/yumevr/plugins` and says whether each is on, off,
  stopped or not answering. Click one to switch it on or off. See `docs/plugins.md`.

The server runs in a second thread (`server_thread.rs`) and hands a `Report` to the window five
times a second. The window is drawn with `egui`: every screen is in `screens.rs`, drawn at fixed
places to match the design, with colors and fonts from `look.rs`.

It looks like the menu in the HMD: the same colors, the same font and the same kinds of boxes,
from the yumeVR design sheet. `look.rs` holds those values under the sheet's names. Sizes are
smaller than in the HMD, because a desktop window is read from closer by.

The font is Figtree, in `fonts/`, under the licence in `fonts/OFL.txt`.
