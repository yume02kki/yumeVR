# yume-lighthouse

Reads Vive trackers and prints where they are. `yume-server vive-trackers` starts this program
and reads what it prints.

The tracking itself is done by [libsurvive](https://github.com/collabora/libsurvive), an open
library that follows Vive devices with their base stations, without SteamVR. This program is a
program of its own for two reasons: the other crates still build on a PC without libsurvive, and
if the C library crashes, the server keeps running and only the trackers go away.

## What it prints

One line every time a tracker has a new position:

```
tracker LHR-1A2B3C4D 0.31 0.95 -0.42 0 0.7071 0 0.7071
```

That is the tracker's serial number, then `x y z` in metres, then its rotation as a quaternion
`x y z w`. x is right, y is up and -z is forward, as everywhere in yumeVR. libsurvive counts z as
up, so the program turns the axes.

The positions are measured from the base stations, not from the Quest's floor. The plugin
`plugins/space-calibrator` lines the two up.

## Build

libsurvive is not in most Linux package stores, so build it first. On Ubuntu:

```
sudo apt install cmake libusb-1.0-0-dev zlib1g-dev liblapacke-dev libopenblas-dev libeigen3-dev
git clone --recurse-submodules https://github.com/collabora/libsurvive.git
cd libsurvive && cmake -B build -DCMAKE_BUILD_TYPE=Release && sudo cmake --build build --target install
sudo ldconfig
```

libsurvive's README has the udev rules that let a normal user read the trackers' USB dongles.

Then, in this folder:

```
cargo build --release
cp target/release/yume-lighthouse ../../target/release/
```

The server looks for `yume-lighthouse` next to itself first, and then where the shell looks.

## Which tracker is worn where

The first tracker seen is the waist, the second the left foot and the third the right foot. The
server prints each one. To fix the roles, write the serial numbers into
`~/.config/yumevr/trackers`:

```
LHR-1A2B3C4D waist
LHR-5E6F7A8B left_foot
LHR-9C0D1E2F right_foot
```

## Pairing a tracker with a dongle

A tracker talks to one dongle, and has to be paired with it once. The window's menu has **Pair a
tracker** for this. It starts this program again with libsurvive's `--pair-device`, which asks
every dongle that has no tracker once a second to pair. Then hold the tracker's button until its
light blinks blue. The light turns green when the tracker is paired.

By hand it is `yume-lighthouse --pair-device`.

The program ends when its input closes, so it never outlives the window. Run by hand with its
input redirected, it needs an input that stays open, such as `sleep 60 | yume-lighthouse`.

## Trying it without trackers

Everything after the program's name is handed to libsurvive, so its pretend tracker works:

```
yume-lighthouse --simulator
```

The libsurvive from October 2026 crashes at the start of `--simulator`, in
`survive_kalman_lighthouse_ootx`, because that function gets no tracker to work on. Adding
`if (tracker == 0) return;` as its first line gets past it. This only matters for the simulator.

## Tried so far

Three Vive Tracker 2018 plugged in with USB cables, on Arch with the udev rules from libsurvive's
README: libsurvive finds all three and reads their settings in a second. No position came out in a
minute, and libsurvive saw no light from a base station at all, so the base stations were most
likely asleep. They sleep when SteamVR closes, if SteamVR's power management is on. A position
needs base stations that are on and in view.

## Not tried

Trackers that give positions, trackers over their dongles, and pairing.
