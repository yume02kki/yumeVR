# yume-quest

The Quest app. It opens a menu that floats in your real room, where you choose a PC, connect, see the PIN and disconnect. Point a controller at a button and pull the trigger.

To move the window, point at it and hold the side button. While you hold it, the thumbstick pushes it farther or pulls it nearer.

## Connecting to the PC

Start `yume-server` on the PC first. The PC and the HMD must be on the same network.

- **Connect** looks for the PC by itself. The first time it shows a PIN: type it on the PC. After that the HMD keeps a key and connects by itself every time the app opens.
- **Other computer** forgets that key and shows a new PIN, for pairing with a different PC.
- **Disconnect** stops talking to the PC.
- **Back to the game** closes the menu. Hold the menu button on the left controller to open it again. This also brings back a window that you left somewhere else.

While it is connected, the app sends your head, hands and buttons to the PC, shows the game's picture in place of your room, and buzzes the controllers when the game asks. While the menu is open the game gets no button presses.

The Quest decompresses the video with its own video chip. Each picture comes with the head position the PC drew it for, and the Quest shifts the picture to where your head is now. That keeps the world still when you turn your head, also when a picture is late.

The app asks Android to keep the Wi-Fi awake while it is on show (`src/wifi.rs`). Left alone the Quest's Wi-Fi naps between packets, and video comes late and with holes.

When a video frame is lost on the way, the frames after it would smear, because each one builds on the one before. The Quest keeps showing the last good picture, still shifted to where your head is, and asks the PC for a complete one. It also reports five times a second how many frames were lost, so the PC can lower the video's bitrate.

If the HMD never finds the PC, the network may be blocking messages to everyone. Then give it the PC's address in a file:

```
echo 192.168.1.20 > pc.txt
adb push pc.txt /sdcard/Android/data/io.github.yume02kki.yumequest/files/pc.txt
```

The game's sound plays in the Quest, and the Quest's mic is sent to the PC. A thread of its own does both, in `src/sound.rs`. The PC only sends sound while its "sound to the HMD" switch is on, and the PC's menu mutes the mic. Android asks nobody for the mic yet, so it has to be allowed once by hand:

```
adb shell pm grant io.github.yume02kki.yumequest android.permission.RECORD_AUDIO
```

Without that the app runs the same, with no mic.

Not built yet: asking for the mic in the HMD, and battery levels.

## Tools

- Rust, with the Quest's target: `rustup target add aarch64-linux-android`
- Java 17 or newer
- `curl`, `zip` and `unzip`
- The Android SDK in `~/Android/Sdk`, or wherever `ANDROID_HOME` points. The first install asks you to accept Google's license:

```
sdkmanager "platform-tools" "platforms;android-34" "build-tools;36.0.0" "ndk;27.3.13750724"
```

- `cmake`, which builds Opus, the sound codec, along with the app.

## Turn on developer mode

A Quest only installs your own apps in developer mode. You do this once.

1. Create a developer organization at [developers.meta.com](https://developers.meta.com) and verify your account there.
2. In the Meta Horizon phone app, open your HMD's settings, then **Developer Mode**, and turn it on.
3. Plug the HMD into the PC with a USB cable that carries data.
4. Put it on and accept **Allow USB debugging**.

`adb devices` should now list the HMD.

## Build and install

```
./run.sh
```

This builds the app, installs it and opens it. `./build.sh` only builds, and leaves the app in `target/yume-quest.apk`.

If adb says there is more than one device, pick yours from `adb devices`:

```
ANDROID_SERIAL=<the first word of its line> ./run.sh
```

To see what the app prints:

```
adb logcat -s RustStdoutStderr
```

## Reading the code

| File | Its one job |
|---|---|
| `src/lib.rs` | Starts everything and runs the main loop |
| `src/scene.rs` | What floats in your room: the window, the controllers and their rays |
| `src/menu.rs` | Which screen the menu shows, and what its buttons ask for |
| `src/pc.rs` | Talks to the PC: pairs, sends your movement, keeps what comes back |
| `src/pc_link.rs` | The wire to the PC, which also finds the PC on the network |
| `src/movement.rs` | Turns your head, hands and buttons into the message for the PC |
| `src/decoder.rs` | Decompresses the PC's video with the Quest's video chip |
| `src/game_picture.rs`, `src/game_picture.vert`, `src/game_picture.frag` | Show a decompressed picture to both eyes |
| `src/game_screen.rs` | One eye's images for the game's picture |
| `src/screens/` | How each screen looks. They are SVG files, and `window.svg` goes around the others |
| `src/drawing.rs` | Turns a screen into pixels, and finds the button at a spot |
| `src/window.rs` | The floating window: where it is, what you point at, and how it moves |
| `src/grab.rs` | Moves the window with your hand |
| `src/window_painter.rs`, `src/window.frag` | Paint the window, with everything on it that moves |
| `src/fade.rs` | A number that glides between 0 and 1. Every animation uses it |
| `src/controllers.rs` | Where the controllers are, where they point and what you press |
| `src/controller_view.rs` | Gets the Quest's own 3D model of each controller |
| `src/model_file.rs` | Reads a 3D model from a GLB file |
| `src/model.rs` | Draws a 3D model |
| `src/ray.rs` | Draws the ray from a controller to the window |
| `src/hmd.rs` | Talks to the HMD through OpenXR |
| `src/room.rs` | Shows your real room, from the HMD's cameras |
| `src/eye_screen.rs` | Draws one eye's picture, with a camera that matches the eye |
| `src/shader.rs` | Loads the small programs that run on the GPU |
| `src/graphics.rs` | Starts OpenGL ES |
| `AndroidManifest.xml` | Tells the Quest that this is a VR app |

The menu's font is [Figtree](https://github.com/erikdkennedy/figtree). Its license is in `fonts/OFL.txt`.
