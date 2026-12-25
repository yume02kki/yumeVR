# yume-runtime

The OpenXR library games load.

## Trying it with a game

Start `yume-server software` and `yume-mock`, then start the game with
`XR_RUNTIME_JSON` set to the full path of `yume-runtime.json`.

Tested so far, through the mock:

| Program | Result |
|---|---|
| `hello_xr -g Vulkan` and `-g Vulkan2` | Works: picture, head, hands, buttons, vibration |
| Godot 4.8 OpenXR demos, Vulkan renderer (`--rendering-method mobile --rendering-driver vulkan`) | Starts and shows both eyes and the hands. Walking can't be tried, see #46 |
| Godot 4.8 OpenXR demos, OpenGL renderer (their default) | Does not start in VR, see #25 |
| The same demo as a Windows program, under Proton (GE-Proton11-19, started with `proton run`, without Steam) | Starts and shows both eyes and the hands |
| A game from Steam | Not tried yet. It needs a Steam account that is logged in |

What works:

- Vulkan, through `XR_KHR_vulkan_enable` and `XR_KHR_vulkan_enable2`
- Swapchains with one image for each eye, or one image with a layer for each eye
- One projection layer in each frame
- LOCAL and VIEW spaces, and spaces that follow a hand
- Touch controllers through the action system, and vibration

What's missing:

| Missing | Issue |
|---|---|
| OpenGL | #25 |
| Refresh rate (`XR_FB_display_refresh_rate`) | #42 |
| STAGE space and play area | #43 |
| OpenXR 1.1 | #44 |
| `xrResultToString`, `xrStructureTypeToString` | #45 |
| Steering from the mock's keyboard | #46 |
| Depth, quad and other extra layers | none yet |
