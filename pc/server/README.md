# yume-server

The PC side. It connects the modules together.

```
yume-server [port] [software] [only-paired] [pretend-trackers]
```

At the start it tries to encode games on the graphics card at the HMD's real size (3664x1920).
If the card cannot, it says why and encodes on the processor at 640x360 instead. `software` picks
the processor from the start. Use it with `yume-mock`, which decodes on the processor and cannot
keep up with the real size.

While no game is running, the test picture is sent, always encoded on the processor.

## Sound and mic

The server makes three sound devices with `pactl`, so it needs PipeWire or PulseAudio:

| Device | What it is |
|---|---|
| `yumeVR` | A speaker. Its sound is compressed with Opus and sent to the HMD. |
| `yumeVR-microphone` | A microphone. Apps that record from it hear the HMD's mic. |
| `yumeVR-microphone-input` | Where the server plays the HMD's mic. Don't use it yourself. |

- When an HMD connects, `yumeVR` becomes the PC's speaker. When it leaves, the speaker from
  before comes back.
- While no HMD is connected, or while it is muted, the microphone gives silence.
- The devices are removed when the server stops, also when it crashes. A small `sh` script waits
  for that.
- `parec` records the speaker and `pacat` plays into the microphone. Both come with
  `pulseaudio-utils`.
- If the devices can't be made, the server says why and runs without sound.

Pick `yumeVR-microphone` as the microphone in the game or voice chat app.

## Pairing

When an HMD asks to pair, the server says so. Type the PIN the HMD shows into the terminal and
press Enter. After that the two keep a key (`~/.config/yumevr/paired_hmds`), every message between
them is sealed, and the HMD comes back without a PIN.

`only-paired` makes the server ignore every HMD that has not paired. Without it, an HMD that
never paired still connects, unsealed. The window's menu has the same switch and remembers it.

## Body trackers

`pretend-trackers` gives games three pretend trackers that hang under the head: waist, left foot
and right foot. It is for testing a game's full body tracking without hardware. Real Vive
trackers are not built, see `pc/trackers/README.md`.
