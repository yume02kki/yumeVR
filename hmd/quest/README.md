# yume-quest

The Quest app. It opens a menu that floats in your real room, where you choose a PC, connect, see the PIN and disconnect. Point a controller at a button and pull the trigger.

To move the window, point at it and hold the side button. While you hold it, the thumbstick pushes it farther or pulls it nearer.

There is no networking yet, so the PC, the PIN and the numbers are examples. The app plays the PC's part:

- **Connect** shows the PIN and connects by itself after a few seconds.
- **Other computer** shows the PIN too, but nothing ever answers.
- **Back to the game** closes the menu. Hold the menu button on the left controller to open it again. This also brings back a window that you left somewhere else.

## Tools

- Rust, with the Quest's target: `rustup target add aarch64-linux-android`
- Java 17 or newer
- `curl`, `zip` and `unzip`
- The Android SDK in `~/Android/Sdk`, or wherever `ANDROID_HOME` points. The first install asks you to accept Google's license:

```
sdkmanager "platform-tools" "platforms;android-34" "build-tools;36.0.0" "ndk;27.3.13750724"
```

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
| `src/menu.rs` | Which screen the menu shows, and what its buttons do |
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
