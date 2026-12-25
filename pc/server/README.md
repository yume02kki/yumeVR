# yume-server

The PC side. It connects the modules together.

```
yume-server [port] [software] [only-paired] [pretend-trackers] [vive-trackers]
```

At the start it tries to encode games on the graphics card at 3664x1920. Games draw bigger than
that, 2560x2688 for each eye, and the picture is squeezed into the video so that its middle stays
sharp (`docs/protocol.md`, Video frame).
If the card cannot, it says why and encodes on the processor at 640x360 instead. `software` picks
the processor from the start. Use it with `yume-mock`, which decodes on the processor and cannot
keep up with the real size.

While no game is running, the test picture is sent, always encoded on the processor.

A game's picture is sent the moment the game finishes it. If the game takes longer than three
frames, the last picture is sent again, so the menu keeps moving.

## Video quality

The HMD reports five times a second how many video frames were lost on the way (`quality.rs`).

- After a report with lost frames, the bitrate drops to 90% of what it was, down to a tenth of
  the full 50 Mbit a second. Half a second of losses in a row halves it.
- After a report without lost frames, 2% of the full bitrate comes back, so a single lost frame
  is made up for in a second.
- When the HMD asks for a complete picture, the next frame is one, at most every 150 ms.
- The status line shows it: `quality: 90%, frames were lost`.
- Only the graphics card's encoder changes its bitrate. The processor's encoder keeps its own.

## Sound and mic

The server makes three sound devices with `pactl`, so it needs PipeWire or PulseAudio:

| Device | What it is |
|---|---|
| `yumeVR` | A speaker. Its sound is compressed with Opus and sent to the HMD. |
| `yumeVR-microphone` | A microphone. Apps that record from it hear the HMD's mic. |
| `yumeVR-microphone-input` | Where the server plays the HMD's mic. Don't use it yourself. |

- When an HMD connects, `yumeVR` becomes the PC's speaker. When it leaves, the speaker from
  before comes back.
- "PC sound in the HMD" in the window's menu switches that off: the PC keeps its own speaker and
  no sound is sent. The choice is remembered in `~/.config/yumevr/sound_stays_on_the_pc`, a file
  that is there while it is off. The microphone is not changed by it.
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
and right foot. It is for testing a game's full body tracking without hardware.

`vive-trackers` reads real Vive trackers through the program `yume-lighthouse`. The window does
this without being asked. The plugin `plugins/space-calibrator` lines them up with the Quest's
floor. See `pc/lighthouse/README.md` for what has been tried with real trackers.

## The menu in VR

Pressing the menu button on a controller opens the yumeVR menu over the game, 1.5 m in front of
you. Point a controller at a button and pull the trigger. Pressing the menu button again closes it.

- While it is open, games get no buttons, sticks or triggers. They still get where the head and
  hands are, so the game keeps drawing.
- The menu button itself is never passed on to games.
- **Recenter** makes the place where you stand and the way you look the middle of the play space.
- **Mute mic** stops playing the HMD's mic into `yumeVR-microphone`.
- **Quit the game** asks the game to stop, the way OpenXR lets a runtime ask. A game may take a
  moment, or ignore it.
- **Plugins** shows a row for each running plugin, with the buttons it asked for.

The menu is drawn on the PC, into the frame, so it works with every HMD and with `yume-mock`.
It needs Vulkan. If Vulkan did not start, the button does nothing you can see.

## Plugins

Every program in `~/.config/yumevr/plugins/` is started as a plugin. `docs/plugins.md` says how
to write one. `~/.config/yumevr/plugins_off` lists the ones that are switched off.
