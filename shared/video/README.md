# yume-video

Encoding and decoding.

There are two encoders. Both make H.264 that `Decoder` and the HMD can read.

- `Encoder` runs on the processor (openh264). It takes a `Picture` and is only fast enough for
  small pictures.
- `CardEncoder` runs on the graphics card through Vulkan Video. It is made for the HMD's real
  picture size.

## The card encoder

`CardEncoder::for_card_picture` takes a picture that already lives on the graphics card, so the
picture never passes through normal memory. `CardEncoder::for_pictures` takes a `Picture` and
copies it to the card first. It is there for tests.

A shared picture is one Vulkan image, exported as an opaque file descriptor by the same card.
The encoder opens it with the settings below, so whoever shares it must have made it the same way:

- format `R8G8B8A8_SRGB` (43), one layer, one mip level, optimal tiling
- usage `SAMPLED | TRANSFER_SRC | TRANSFER_DST`
- flag `MUTABLE_FORMAT`
- its own memory (a dedicated allocation)

Before each `encode_card_picture` the owner must leave the image in the layout
`TRANSFER_SRC_OPTIMAL` and release it to `VK_QUEUE_FAMILY_EXTERNAL`. The encoder gives it back
the same way before the call returns.

Each frame takes two steps on the card:

1. A compute shader (`shaders/rgb_to_yuv.comp`) turns the colours into brightness and colour
   difference, which is what H.264 stores. The two results are copied into the encoder's picture.
2. Vulkan Video encodes that picture. Every frame refers only to the frame before it, and a
   keyframe is made when asked for or after `frames_between_keyframes` frames.

If the card cannot do this, `CardEncoder` returns `VideoError::NoCardEncoder` with the reason in
words, and the caller can use `Encoder` instead.

## Cards

| Card | State |
| --- | --- |
| AMD (Mesa RADV) | Tested on a Radeon 680M with Mesa 25.2. RADV only offers the encoder when `RADV_PERFTEST=video_encode` is set. |
| NVIDIA | Not tested yet. This is the card yumeVR is meant for. The driver offers the same Vulkan Video extensions. |
| Intel | Not tested. |

## Tests

Tests that need the card encoder skip themselves when the card has none. To run them on RADV:

```
RADV_PERFTEST=video_encode cargo test -p yume-video
```

## The shader

`shaders/rgb_to_yuv.spv` is the compiled shader and is part of the repo. After changing
`shaders/rgb_to_yuv.comp`, compile it again:

```
glslangValidator -V shared/video/shaders/rgb_to_yuv.comp -o shared/video/shaders/rgb_to_yuv.spv
```

## Things to know

- The stream says H.264 level 5.2 at most, because the processor decoder does not know higher
  levels. The HMD's picture at 90 frames a second is past that level's limit. The processor
  decoder does not mind. The Quest's decoder has not been tried.
- Picture order numbers go up by one per frame. The processor decoder holds pictures back when
  they go up by two.
