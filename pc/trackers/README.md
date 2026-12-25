# yume-trackers

Knows where the body trackers are: waist, left foot and right foot.

There are two sources:

- **Pretend trackers.** `Trackers::pretend()` hangs a waist under the head and stands two feet on
  the floor, turned the way the head faces. It is there so that the path from the server to a game
  can be tested without hardware.
- **Vive trackers.** `Trackers::lighthouse()` starts the program `yume-lighthouse` and reads the
  lines it prints. `pc/lighthouse/README.md` says what the lines are, how to build that program,
  and how each tracker gets its role. A tracker that says nothing for a second counts as lost.

Vive trackers are measured from their base stations, not from the Quest's floor, so they show up
in the wrong place until the two are lined up. That step is not built (#36).
