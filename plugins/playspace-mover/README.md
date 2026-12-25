# playspace-mover

An example yumeVR plugin, with the same buttons as the playspace mover for SteamVR.

- Hold **Y** (left hand) or **B** (right hand) for a third of a second. That hand now grabs the
  world: move it and the play space follows, so you can pull yourself through a game.
- When both hands grab, the one that grabbed last leads.
- Click the **left stick** to go back to where you started. Its page in the menu has a Reset
  button that does the same.

It uses nothing but the standard library. `docs/plugins.md` explains the lines it reads and
writes, and how to install it.
