# yume-overlay

The menu that opens over a game when you press the menu button.

It decides three things and touches no graphics card:

- **What the menu shows.** `Overlay::step` takes the controllers and the facts to show (time,
  batteries, round trip, plugins) and draws the menu into plain bytes, 1200 by 800, in the look of
  the yumeVR design sheet. `take_new_picture` gives the picture out when it changed.
- **Where it hangs.** It opens 1.5 m in front of you and then stays there in the room.
  `quads_for_each_eye` gives, for a head position, where the menu and the pointing ray land in
  each eye's picture.
- **How it comes and goes.** Opening takes a fifth of a second: the game behind it dims, and the
  menu fades in, grows a little and rises into place. Closing runs the same backwards. `move_on`
  takes the time and moves this along. The game gets its buttons back the moment you close the
  menu, not when the fading ends.
- **What you feel.** The pointing hand gets a small tick when its pointer comes onto a button
  and a bigger one when it presses one. `take_tick` gives it out and the server sends it as a
  vibration.
- **What you point at.** A ray from a controller lights up the button it hits, and pulling the
  trigger presses it. `step` returns the presses the server has to act on.

The compositor puts the picture into the frame. The server acts on the presses.

To look at the menu without an HMD:

```
cargo run -p yume-overlay --example picture menu.ppm
cargo run -p yume-overlay --example picture plugins.ppm plugins
```

Text is drawn with the `fontdue` crate from the Figtree files in `pc/app/fonts`.
