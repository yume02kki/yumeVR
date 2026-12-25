# Writing a plugin

A plugin is a small program that reads where the HMD, the controllers and the trackers are, and
says how to move them before games see them. A playspace mover and a space calibrator are both
plugins of this kind. `plugins/playspace-mover` is a full example in about 110 lines, and
`plugins/space-calibrator` is a bigger one.

A plugin can be written in any language. yumeVR starts it, writes lines of text to its standard
input and reads lines of text from its standard output. It needs no library.

## Installing one

Put the program in `~/.config/yumevr/plugins/` and make sure it may be run (`chmod +x`). Every
program in that folder is started when yumeVR starts. The window's menu has a **Plugins** screen
that lists them and switches each one on or off. What your program writes to standard error shows
up in yumeVR's own output, which helps while you build it.

```
cargo build -p yume-playspace-mover
mkdir -p ~/.config/yumevr/plugins
cp target/debug/playspace-mover ~/.config/yumevr/plugins/
```

## What yumeVR tells the plugin

Every time the HMD reports new positions, about 90 times a second, the plugin gets these lines:

```
head 0.00000 1.60000 0.00000 0.00000 0.00000 0.00000 1.00000
left -0.20000 1.30000 -0.40000 0.00000 0.00000 0.00000 1.00000
right none
waist none
left_foot none
right_foot none
left_input 0.000 0.000 0.000 0.000 0 0 0 0
right_input 1.000 0.000 0.000 0.000 0 0 0 1
frame
```

- A device line is `x y z` in metres, then its rotation as a quaternion `x y z w`. `none` means
  the device is not tracked. x is right, y is up and -z is forward, as in OpenXR.
- An input line is `trigger grip stick_x stick_y`, then four buttons as 0 or 1:
  `primary secondary menu stick_click`. Primary is A or X, secondary is B or Y.
- These are always the positions from the HMD, before any plugin changed them.
- `pressed 0` comes just before `frame` when you pressed one of the plugin's own buttons in the
  menu. The number counts its buttons from 0.
- `frame` ends the update.

## What the plugin answers

After every `frame` the plugin writes any of these lines, and then `done`:

| Line | What it does |
|---|---|
| `space x y z qx qy qz qw` | Moves the whole play space: every device is turned by the rotation, then moved by `x y z`. |
| `device NAME x y z qx qy qz qw` | Does the same to one device. NAME is `left`, `right`, `waist`, `left_foot` or `right_foot`. |
| `page` | Starts a new page for the menu in VR, and forgets the old one. |
| `line TEXT` | Adds a line of text to the page, four at most. |
| `button TEXT` | Adds a button to the page, six at most. |
| `done` | Ends the answer. |

- No change is `0 0 0 0 0 0 1`.
- What a plugin said stays in force until it says something else. It does not have to repeat it.
- The head cannot be moved alone, only with the whole space, because the HMD needs the head's real
  position to keep the picture steady.
- A plugin with one or two buttons shows them in its row of the Plugins page, with its first
  line. A plugin with more gets an **Open** button there and a page of its own, with all its
  lines and buttons.
- Lines that make no sense are skipped: wrong count of numbers, a number that is not finite, a
  rotation that is not one long, an unknown device.
- Write a newline after every line and flush the output after `done`.

The smallest plugin, in a shell script. It lifts the play space by half a metre:

```sh
#!/bin/sh
while read word rest; do
  if [ "$word" = frame ]; then
    echo "space 0 0.5 0 0 0 0 1"
    echo done
  fi
done
```

## What yumeVR does when a plugin goes wrong

- **It crashes or exits.** Its changes are dropped at once. It shows as "Stopped" in the window
  until you switch it off and on again.
- **It hangs.** A plugin that has not written `done` for one second shows as "Not answering" and
  its changes are dropped. They count again as soon as it answers.
- **It is slow to read.** yumeVR never waits for a plugin. Updates that the plugin did not read in
  time are thrown away, so it always gets fresh ones.

A plugin runs as your own user and can do anything you can. Only install plugins you trust.

## Several plugins

They are started in the order of their file names. Every plugin sees the same positions from the
HMD. Their changes are then put on top of each other in that order: the first plugin's change is
done first.

## Not built yet

- More than three plugins in the menu in VR.
