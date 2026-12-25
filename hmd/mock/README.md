# yume-mock

A pretend HMD for testing on the PC.

```
yume-mock [PC address] [picture.ppm] [mic.wav] [muted] [pair]
```

- `picture.ppm`: the newest picture is saved there once a second.
- `mic.wav`: this sound is sent as the mic, over and over. It must be 16-bit at 48,000 samples a
  second.
- `muted`: no mic packets are sent.
- `pair`: the mock pairs with the PC and seals everything. The first time it prints a PIN to
  type on the PC. The key is kept in `~/.config/yumevr/mock_hmd`, so later runs need no PIN.
  Delete that file to pair from the start.

The mock has no speaker. Each second it prints the pitch and loudness of the game sound it
received, and how many gaps it had to cover.
