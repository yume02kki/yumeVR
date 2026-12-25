# yume-compositor

Merges the game's images into one frame and draws the menu over them.

The game's runtime shares its swapchain images as file descriptors. The compositor opens them on
its own Vulkan device and scales each eye's picture into its half of one wide frame on the graphics
card. The frame then goes to the encoder in one of two ways: it stays on the card and is shared
with the encoder, or it is copied out as plain red, green and blue bytes.

- `Compositor::new(width, height)` sets up Vulkan and the output frame.
- `Compositor::squeezing(drawn, sent, eyes)` does the same, but everything is drawn into a bigger
  picture first. A last step, `squeeze_pass.rs` with `squeeze.frag`, then draws that picture into
  the smaller frame, and keeps more pixels for the middle of each eye than for its edges.
- `add_swapchain` takes over the shared images of one swapchain.
- `merge` draws the given views side by side and returns the frame as bytes.
- `set_overlay_picture` takes the menu's picture as bytes. `merge` and `merge_for_the_encoder`
  take one `DrawnOnTop` for each eye and draw it over the views: first the game's extra layers,
  then the menu, with a dot where a controller points, and the pointing ray. An empty list draws
  nothing.
- `share_frame` gives out the frame as a file descriptor, made the way `yume-video` expects.
- `merge_for_the_encoder` draws the views and hands the frame over on the card. Whoever took
  `share_frame` must hand it back before the next merge.
- `remove_swapchain` and `remove_game` let go of images that are no longer used.

It must use the same graphics card as the game. Both pick the first one Vulkan lists.

## The menu

The menu is drawn by a small Vulkan pipeline in `overlay_pass.rs`, after the views are copied
into the frame. Its shaders are in `shaders/`. The `.spv` files are the compiled shaders and
are part of the repo, so building needs no shader compiler. After changing a shader:

```
glslangValidator -V shaders/overlay.vert -o shaders/overlay_vert.spv
glslangValidator -V shaders/overlay.frag -o shaders/overlay_frag.spv
glslangValidator -V shaders/layer.frag -o shaders/layer_frag.spv
glslangValidator -V shaders/squeeze.vert -o shaders/squeeze_vert.spv
glslangValidator -V shaders/squeeze.frag -o shaders/squeeze_frag.spv
```

With no views and a menu, the frame is the menu on black. That is what you see when you open the
menu while no game is running.

## Extra layers

A game may hand in more than its main picture: a second picture for each eye, or a flat sign
placed in the room (an OpenXR quad layer). Each is a `GameLayer`: which part of which swapchain
image to show, a matrix that places it in the eye's picture, and how to blend it. They are drawn
in the same render pass as the menu, by a second pipeline that shares the menu's vertex shader
and uses `layer.frag`. That shader reads straight from the game's image, so no copy is made.
A layer whose image is unknown is skipped.
