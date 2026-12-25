# yume-quest

The Quest app. For now it opens and shows a simple scene that follows your head: a checkered floor with four colored cubes around you. It has no networking and uses no other yumeVR module.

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

To see what the app prints:

```
adb logcat -s RustStdoutStderr
```

## Reading the code

| File | Its one job |
|---|---|
| `src/lib.rs` | Starts everything and runs the main loop |
| `src/hmd.rs` | Talks to the HMD through OpenXR |
| `src/eye_screen.rs` | Draws one eye's picture, with a camera that matches the eye |
| `src/scene.rs` | The floor and cubes |
| `src/graphics.rs` | Starts OpenGL ES |
| `AndroidManifest.xml` | Tells the Quest that this is a VR app |
