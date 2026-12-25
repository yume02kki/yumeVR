# yume-trackers

Knows where the body trackers are: waist, left foot and right foot.

So far the only source is a pretend one. `Trackers::pretend()` hangs a waist under the head and
stands two feet on the floor, turned the way the head faces. It is there so that the path from
the server to a game can be tested without hardware.

Real Vive trackers are not built. They need this module to talk to the trackers' USB dongles and
the base stations, and a step that lines their positions up with the Quest's own (#36).
