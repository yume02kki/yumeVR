# yume-compositor

Merges the game's images into one frame.

The game's runtime shares its swapchain images as file descriptors. The compositor opens them on
its own Vulkan device, scales each eye's picture into its half of one wide frame on the graphics
card, and hands that frame back as plain red, green and blue bytes for the encoder.

- `Compositor::new(width, height)` sets up Vulkan and the output frame.
- `add_swapchain` takes over the shared images of one swapchain.
- `merge` draws the given views side by side and returns the frame.
- `remove_swapchain` and `remove_game` let go of images that are no longer used.

It must use the same graphics card as the game. Both pick the first one Vulkan lists.
