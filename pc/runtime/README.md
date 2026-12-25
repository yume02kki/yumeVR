# yume-runtime

The OpenXR library games load.

## Trying it with a game

Start `yume-server software` and `yume-mock`, then start the game with
`XR_RUNTIME_JSON` set to the full path of `yume-runtime.json`.

Tested so far, through the mock:

| Program | Result |
|---|---|
| `hello_xr -g Vulkan` and `-g Vulkan2` | Works: picture, head, hands, buttons, vibration |
| Godot 4.8 OpenXR demos, Vulkan renderer (`--rendering-method mobile --rendering-driver vulkan`) | Starts and shows both eyes and the hands. Walking has not been tried since the mock got stick keys |
| Godot 4.8 OpenXR demos, OpenGL renderer (their default) | Does not start in VR, see #25 |
| The same demo as a Windows program, under Proton (GE-Proton11-19, started with `proton run`, without Steam) | Starts and shows both eyes and the hands |
| A small Godot 4.8 project whose action map binds `/interaction_profiles/htc/vive_tracker_htcx` | Sees the waist and both feet as Vive trackers, and no tracker for the other roles |
| VRChat from Steam (Proton Experimental, xrizer 0.6) | Starts in VR and shows its login screen in both eyes. The hand's ray, the trigger and the game's sound work. Not tried past the login, see #28 |

What works:

- Vulkan, through `XR_KHR_vulkan_enable` and `XR_KHR_vulkan_enable2`
- Swapchains with one image for each eye, or one image with a layer for each eye
- OpenXR 1.0 and 1.1 games
- Up to 16 layers in each frame: projection layers and quad layers. The first projection layer
  is the picture. Every later layer is drawn over it in the order the game gave them, with the
  blending its flags ask for
- VIEW, LOCAL, STAGE and LOCAL_FLOOR spaces, and spaces that follow a hand. The server measures
  positions from the floor, so LOCAL, STAGE and LOCAL_FLOOR are the same space
- `xrGetReferenceSpaceBoundsRect` answers that no play area is known
- `XR_FB_display_refresh_rate`, which answers 90 Hz and accepts no other rate
- `xrResultToString` and `xrStructureTypeToString`, with the names from `openxr-sys`
- `xrLocateSpaces`
- Touch controllers through the action system, and vibration

What's missing:

| Missing | Issue |
|---|---|
| OpenGL | #25 |
| Depth, cylinder, cube and equirect layers | none yet |
| The size of the play area | none yet |

A quad layer is sent to the server as the head sees it when the frame ends, so it is left out of
a frame while the head is not tracked. A layer of a kind that is not built is skipped.

## SteamVR games

Many games only speak OpenVR, SteamVR's own language. [xrizer](https://github.com/Supreeeme/xrizer)
translates OpenVR to OpenXR, so such a game can use yumeVR without SteamVR running.

1. Download an xrizer release and unzip it somewhere in your home folder.
2. Start `yume-server` before the game. Steam runs a game in a container, and the server's socket
   has to exist when that container is made.
3. In Steam, open the game's properties and set its launch options to this, as one line, with
   your own paths and your own user number in place of `1000` (`id -u` prints it):

```
XR_RUNTIME_JSON=/home/you/yumeVR/pc/runtime/yume-runtime.json VR_OVERRIDE=/home/you/xrizer-v0.6 PRESSURE_VESSEL_FILESYSTEMS_RW=/run/user/1000/yumevr.sock %command%
```

- `XR_RUNTIME_JSON` chooses yumeVR as the OpenXR runtime.
- `VR_OVERRIDE` makes the game load xrizer where it would load SteamVR.
- `PRESSURE_VESSEL_FILESYSTEMS_RW` lets the container see the server's socket. Files in your home
  folder are visible in the container without it.

The same three settings also work when they are set for Steam itself, before it starts. If
SteamVR is running, close it first. xrizer writes its log to `~/.local/state/xrizer/xrizer.txt`,
and the runtime's own lines land in Steam's `logs/console-linux.txt`.

## Body trackers

Trackers the server knows about (waist, left foot, right foot) are shown to games as Vive
trackers, through `XR_HTCX_vive_tracker_interaction`. A game binds a pose action to
`/user/vive_tracker_htcx/role/waist/input/grip/pose` (or `left_foot`, `right_foot`) under the
profile `/interaction_profiles/htc/vive_tracker_htcx`, and locates its action space as it does
for a hand. A role without a tracker has no profile and cannot be located.

To try it without hardware, start the server with `pretend-trackers`.

Not built: the `XrEventDataViveTrackerConnectedHTCX` event (a game learns about a new tracker
from the interaction profile change instead), the other roles, and tracker buttons.

## What the server keeps for itself

The menu button never reaches a game: the server uses it to open the yumeVR menu, and while that
menu is open the server reports every button, stick and trigger as released. When you choose
"Quit the game" there, the server says so in its tracking answer and the runtime moves the
session to `STOPPING`, as if the game had called `xrRequestExitSession`.
