# yume-audio

Turns sound into Opus and back.

Sound is 48,000 samples a second, cut into pieces of 10 ms. Game sound is stereo and the mic is
mono. There is no network, speaker or microphone in here.

- `SoundEncoder` compresses one piece. `SoundDecoder` rebuilds it, and covers a missing piece
  with a short fade instead of a click.
- `Playback` is what a receiver uses: add pieces as they arrive and take one piece every 10 ms.
  When none is waiting it covers the gap, and after a tenth of a second it plays silence.
- `read_wav` and `write_wav` handle plain 16-bit WAV files at 48,000 samples a second.
- `tone_piece`, `loudness` and `pitch` make and measure test tones.

Try it without any server:

```
cargo run -p yume-audio --example round_trip -- in.wav out.wav
```

It needs the Opus library: `sudo apt install libopus-dev`.
