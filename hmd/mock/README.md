# yume-mock

A pretend HMD for testing on the PC.

```
yume-mock [PC address] [picture.ppm] [mic.wav] [muted] [pair] [still]
```

- `picture.ppm`: the newest picture is saved there once a second.
- `mic.wav`: this sound is sent as the mic, over and over. It must be 16-bit at 48,000 samples a
  second.
- `muted`: no mic packets are sent.
- `still`: the head and hands stay where they start, instead of walking in a circle, and the
  right hand does not squeeze by itself.

Keys in the window stand in for the controllers, to try the menu, plugins and games:

| Key | What it does |
|---|---|
| M | The menu button |
| Arrow keys | Turn the right hand, to aim its ray |
| Space | The right trigger |
| G | The right grip |
| C | Presses the right stick in |
| W A S D | The left stick, which walks in most games |
| Q E | The right stick to the left and right, which turns in most games |
| J K | The right hand's lower and upper button (A and B on a Touch controller) |
- `pair`: the mock pairs with the PC and seals everything. The first time it prints a PIN to
  type on the PC. The key is kept in `~/.config/yumevr/mock_hmd`, so later runs need no PIN.
  Delete that file to pair from the start.

The mock has no speaker. Each second it prints the pitch and loudness of the game sound it
received, and how many gaps it had to cover.
