# yume-mock

A pretend HMD for testing on the PC.

```
yume-mock [PC address] [picture.ppm] [mic.wav] [muted]
```

- `picture.ppm`: the newest picture is saved there once a second.
- `mic.wav`: this sound is sent as the mic, over and over. It must be 16-bit at 48,000 samples a
  second.
- `muted`: no mic packets are sent.

The mock has no speaker. Each second it prints the pitch and loudness of the game sound it
received, and how many gaps it had to cover.
