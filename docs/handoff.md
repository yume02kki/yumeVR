# Handoff: continuing with #14

Written on 2026-12-25, at commit `4ce1a39`. Everything is pushed to `main`. 219 tests pass, and
`cargo clippy --all-targets` and `cargo fmt --all --check` are clean.

Read `docs/architecture.md` and `docs/protocol.md` first. They are the rules; if something in them
looks wrong, say so instead of changing it.

## How Ben wants to work

- He is building yumeVR to learn, so he needs to follow every line.
- After each step, walk through the code and explain any Rust that is new.
- Simple, readable code: clear names, short functions, no macros of our own, no clever generics.
  `#[derive(...)]` and standard macros like `assert_eq!` are fine.
- `unsafe` only where there is no other way, and then explain why.
- Avoid code comments. Each crate has one short comment at the top of `lib.rs`, and
  `pc/runtime/src/entry.rs` has one that states the promise behind its `unsafe` code.
- Ask before adding any dependency.
- Small steps do not need his ok first. For big or unclear decisions, ask.
- Commit and push whenever it makes sense. Messages are a few lowercase words, with no co-author
  line and no mention of AI.
- Do not touch `hmd/quest`. Another agent works on the Quest app.

## Setting up the other PC

- Rust 1.97 or newer (the code uses the 2024 edition and `if let ... && ...`).
- `nasm` and a C compiler: the `openh264` crate builds Cisco's encoder from source.
- Vulkan: `libvulkan.so` must exist, because the runtime links against it.
- The OpenXR SDK with `hello_xr` (on Arch, the `openxr` package).
- X11 or Wayland development libraries for the mock's window (`minifb`).
- Git: GitHub rejects pushes that carry a private email. In this repo run
  `git config user.email` and set it to the account's GitHub noreply address if it is not already.

## What exists

| Crate | Folder | State |
|---|---|---|
| `yume-common` | `shared/common` | `Pose`, `PcTime`, `HmdTime`, `Eye`, `ControllerState`. #6 done |
| `yume-protocol` | `shared/protocol` | Header, all 11 messages, chunks, reassembly, saved sample packets. #7 done |
| `yume-net` | `shared/net` | `Connection` over UDP or a fake network, pings, clock comparison, 3 second silence rule. #8 done for the MVP |
| `yume-video` | `shared/video` | H.264 `Encoder` and `Decoder` on the `openh264` crate. #18 done |
| `yume-ipc` | `pc/ipc` | Unix socket between a game and the server. Carries the head pose only |
| `yume-runtime` | `pc/runtime` | The OpenXR library. `hello_xr` opens a session, then stops. #13 done |
| `yume-server` | `pc/server` | Receives poses, streams a test picture as video, answers games over IPC |
| `yume-mock` | `hmd/mock` | Sends a circling head pose, decodes the video, shows it in a window |

Not started: `pc/compositor`, `hmd/quest` (someone else's).

## Running it

Three terminals, from the repo root:

```
cargo run -p yume-server
cargo run -p yume-mock
XR_RUNTIME_JSON=$PWD/pc/runtime/yume-runtime.json hello_xr -g Vulkan
```

- The server prints a status line each second: HMD, round trip, head position, frames sent, time
  per video step, and how many games are connected.
- The mock opens a window with two eye pictures, each with a white square that follows the head.
- `hello_xr` prints `RuntimeName=yumeVR`, the runtime logs
  `session opened; the head is at x .. y .. z ..`, and then `hello_xr` fails at
  `xrEnumerateReferenceSpaces`. That is the current end of the road and where #14 starts.

`XR_RUNTIME_JSON` selects our runtime for one command only. Nothing is installed system-wide. The
manifest points at `target/debug`, so build first.

## How the runtime is laid out

- `entry.rs` is the only file with `unsafe`. Each function checks its pointers for null, turns them
  into references, and calls into `runtime.rs`.
- `runtime.rs` is safe Rust with tests. It holds at most one instance and one session. A handle is
  a number that counts up and is never reused, so a bad handle is an error, not a crash.
- `unsupported.rs` has one stub per OpenXR core call that is not built. A stub logs the call's name
  and returns `XR_ERROR_FUNCTION_UNSUPPORTED`. The loader needs a real function for every core
  call, or it crashes on a null pointer.
- To build a new call: write it in `entry.rs`, add it to `built_function`, and delete its stub and
  its line in `stub_for` in `unsupported.rs`.

## #14: take finished pictures from the game

The issue: give the game a swapchain to draw into, set its frame pace, and pass each finished
picture to the server. Use `XR_KHR_vulkan_enable`. Done when `hello_xr` draws at the HMD's refresh
rate, pictures reach the server without a copy through normal memory, and frame timing is tested
without a graphics card.

`hello_xr` calls these, in this order, after the session opens. Each one is a stub today:

1. `xrEnumerateReferenceSpaces`, `xrCreateReferenceSpace`, `xrDestroySpace`
2. `xrCreateActionSet`, `xrCreateAction`, `xrStringToPath`, `xrSuggestInteractionProfileBindings`,
   `xrCreateActionSpace`, `xrAttachSessionActionSets`
3. `xrGetSystemProperties`
4. `xrEnumerateSwapchainFormats`, `xrCreateSwapchain`, `xrEnumerateSwapchainImages`
5. `xrPollEvent`, with the session state events that lead to `xrBeginSession`
6. Each frame: `xrWaitFrame`, `xrBeginFrame`, `xrSyncActions`, `xrGetActionState*`,
   `xrLocateSpace`, `xrLocateViews`, `xrAcquireSwapchainImage`, `xrWaitSwapchainImage`,
   `xrReleaseSwapchainImage`, `xrEndFrame`
7. On exit: `xrEndSession`, `xrDestroySwapchain`, `xrDestroyAction`, `xrDestroyActionSet`

A sensible order of small steps:

1. **Spaces and actions as plain bookkeeping.** No graphics. Actions can report "nothing pressed"
   for now; real input is #17. After this, `hello_xr` should fail at the swapchain calls instead.
2. **Session states and the frame loop without pictures.** `xrPollEvent`, `xrBeginSession`,
   `xrWaitFrame`, `xrBeginFrame`, `xrEndFrame`. Put the pacing in `runtime.rs` as a function of
   time passed in by the caller, the way `Connection::poll` takes `now_nanos`. That is what makes
   "frame timing is tested without a graphics card" possible.
3. **`xrLocateViews` from the real head pose**, using the IPC that already exists. This is #16's
   territory, so do only what `hello_xr` needs.
4. **Swapchains.** This is the hard part and needs decisions from Ben, below.
5. **Hand each finished picture to the server**, replacing `pc/server/src/test_picture.rs`.

### Decisions to bring to Ben before step 4

- **Vulkan bindings.** The runtime must create images on the game's Vulkan device. Today it calls
  one Vulkan function through a hand-written declaration in `entry.rs`. Swapchains need dozens of
  functions and structs, so a bindings crate such as `ash` is the realistic choice. It is a new
  dependency, so ask.
- **Passing pictures to the server without a copy.** This means exporting the image's memory as a
  file descriptor and sending that descriptor over the Unix socket. The standard library cannot
  send file descriptors, so `yume-ipc` needs a dependency such as `rustix` or `libc`, and some
  `unsafe`. This is also the open box on #12.
- **Who imports the picture.** The server then needs Vulkan too, to read the shared image and feed
  the encoder. That is close to what `yume-compositor` (#15) is for. Agree where it lives.
- **A simpler first version.** Copying pixels through normal memory would get `hello_xr` on screen
  much sooner, but it breaks the "without a copy" box. Ask whether a copying version is wanted as a
  stepping stone.

## Things that are easy to trip over

- **Timestamps in `yume-protocol` and `yume-net` are plain `u64`.** The header and `Connection`
  work in both directions, so they cannot know whose clock it is. `PcTime` and `HmdTime` are used
  in the two programs.
- **The message counter counts every message, not only video.** The HMD cannot tell that a whole
  video frame was lost, so it cannot ask for an early keyframe. Fixing that needs a protocol
  change, which is Ben's call.
- **The encoder's bitrate is a target, not a limit.** Frame skipping is off so that every picture
  gives a frame, and OpenH264 prints a warning about it at start.
- **Development builds are optimised** in the root `Cargo.toml`. Without that the server manages
  about 32 frames a second instead of 90.
- **Each program is one loop on one thread** that sleeps 1 ms between steps. The "round trip" in
  the status line therefore reads about 1 ms even on one machine.
- **The video is 640x360**, a placeholder in `pc/server/src/test_picture.rs`. The runtime reports
  1832x1920 per eye, a placeholder in `pc/runtime/src/runtime.rs`. Neither comes from the HMD yet.
- **After 3 seconds of silence a `Connection` forgets half-received messages and its clock
  comparison**, because the other side may be a restarted program that counts from 1 again.
- **A mock that starts within 3 seconds of another one leaving** shows broken frames for up to a
  second, until the next regular keyframe.
- **The runtime always picks the first graphics card** Vulkan lists.
- **Tests that start a server use their own socket path.** When running the real programs next to
  another running server, set `XDG_RUNTIME_DIR` to a scratch folder so the sockets do not clash.

## Protocol gaps filled in code but not written in `docs/protocol.md`

Ben has seen this list and has not yet said whether to add it to the doc.

- Vibration's "which controller" is 1 for left and 2 for right.
- Video format numbers: H.264 is 1.
- Hello's field of view is four angles per eye in the order left, right, up, down.
- Bye's reason is kept as a plain number, because no reasons are listed.
- An unknown device in a Pose and an unknown video format in a Hello are skipped, not refused.
- The default UDP port is 9944 (`DEFAULT_UDP_PORT` in `yume-net`).

## Open boxes on issues already worked on

- **#5:** CI, the check that modules only use what the architecture allows, the README template
  and the licence.
- **#9:** `yume-server status` as a separate command. The server prints its own status line.
- **#10:** movement from a script file, and mouse and keyboard control.
- **#12:** passing a graphics memory handle between programs.
- **#19:** `hello_xr`'s real picture in the mock. A test pattern is streamed instead.
- TCP, the handshake and PIN pairing are designed in the protocol but not built.

## Owed to Ben

A walkthrough of the code he has not been taken through yet: everything in `yume-protocol` after
`Pong` and `Vibration`, all of `yume-net` and `yume-video`. He planned to review `shared` himself.
