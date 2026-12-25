# yume-server

The PC side. It connects the modules together.

```
yume-server [port] [software]
```

At the start it tries to encode games on the graphics card at the HMD's real size (3664x1920).
If the card cannot, it says why and encodes on the processor at 640x360 instead. `software` picks
the processor from the start. Use it with `yume-mock`, which decodes on the processor and cannot
keep up with the real size.

While no game is running, the test picture is sent, always encoded on the processor.
