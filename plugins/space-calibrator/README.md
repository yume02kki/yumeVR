# space-calibrator

A yumeVR plugin that lines up Vive trackers with the HMD's room.

Vive trackers are measured from the base stations. The HMD and its controllers are measured from
the HMD's own floor. The two rooms do not match: one is turned and shifted against the other.
This plugin finds the turn and the shift, and moves all three trackers by it.

## Install

```
cargo build --release -p yume-space-calibrator
mkdir -p ~/.config/yumevr/plugins
cp target/release/space-calibrator ~/.config/yumevr/plugins/
```

## Use

Open the menu in VR, then **Plugins**, then **Open** next to space-calibrator.

| Button | What it does |
|---|---|
| Source | Which device of the HMD you hold the tracker against: the left controller, the right one or the HMD itself. |
| Tracker | Which of the three trackers you hold against it. |
| Continuous | Off: it samples for ten seconds and stops. On: it keeps sampling and lines up again every second, until you press Stop. For that the tracker has to stay fixed to the source, for example strapped to the HMD. |
| Start / Stop | Starts or stops the sampling. |
| Clear | Forgets what was found. |

Hold the tracker tight against the source, press **Start**, and wave the two around together.
Turn them every way: tilt, roll and swing. Turning around one line only is not enough, and the
plugin says so.

What it finds is kept in `~/.config/yumevr/space-calibration` and used again the next time.

## How it works

- `fit.rs` does the fitting. Two devices that are held together turn around the same line
  between any two moments, and each room sees that line in its own directions. The turn between
  the rooms is the one that brings the lines of one room onto the lines of the other (Horn's
  method). With the turn known, the shift and the place of the tracker on the source are six
  unknowns, solved by least squares.
- After a fit it measures how far the samples are still off. More than 3 cm is a bad fit and is
  not used.
- `calibrator.rs` holds the buttons, the sampling and the saved file.
- `maths.rs` has the quaternions.

## Not tried

Real trackers. The tests wave a made-up tracker. The two tracking systems also report with
different delays, which the fit does not correct for, so wave slowly.
