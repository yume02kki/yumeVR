# How yumeVR fits together

A map of the codebase. Read this before picking up any other issue.

A game gives its picture to our **runtime**. The runtime passes it to the **server**, a separate program, which flattens it, draws the menu over it, compresses it and sends it over Wi-Fi, together with the PC's sound. The **HMD** shows it and sends back movement, buttons and mic sound. Until the Quest app exists, the **mock** stands in for the HMD.

```mermaid
flowchart LR
  subgraph game["Game process"]
    G[Game] --> R[yume-runtime]
  end
  subgraph pc["Server process: yume-server, or yume-app with its window"]
    C[yume-compositor] --> V[yume-video]
    O[yume-overlay] --> C
    P[yume-plugins]
    A[yume-audio]
    N[yume-net]
    V --> N
    A <--> N
  end
  R <-- yume-ipc --> C
  N <-- "Wi-Fi: yume-protocol" --> H["yume-mock, later yume-quest"]
  P <-- "lines of text" --> X[Plugin processes]
```

| Module | Its one job | May use |
|---|---|---|
| `yume-common` | Types that several modules share | none |
| `yume-protocol` | Turns messages into bytes and back | common |
| `yume-pairing` | Pairs an HMD with a PC by a PIN, and seals messages | protocol |
| `yume-net` | Sends those bytes over the network | common, protocol, pairing |
| `yume-ipc` | Links the runtime inside a game to the server | common |
| `yume-runtime` | The OpenXR library games load | common, ipc |
| `yume-compositor` | Merges the game's images into one frame and draws the menu over them | common |
| `yume-overlay` | The menu over a game: what it shows, where it hangs, what you point at | common |
| `yume-plugins` | Runs plugins and adds up the changes they ask for | common |
| `yume-trackers` | Knows where the body trackers are | common |
| `yume-video` | Encoding and decoding | common |
| `yume-audio` | Turns sound into Opus and back | none |

Four programs connect the modules:

| Program | What it is | May use |
|---|---|---|
| `yume-server` | The PC side, including game sound and the virtual mic | every module except runtime |
| `yume-app` | The yumeVR window. It runs the server inside itself and shows its status | server, net, common |
| `yume-mock` | A pretend HMD for testing | common, protocol, net, video, audio, pairing |
| `yume-quest` | The real HMD app | common, protocol, net, pairing |

`yume-lighthouse` is a fifth program, in `pc/lighthouse`. It reads Vive trackers with libsurvive, a C library, and prints where they are as lines of text. The server starts it and reads the lines through `yume-trackers`. It uses no module, and it is a workspace of its own, so the rest builds without libsurvive.

A plugin is another kind of program. It uses no module at all: it only reads and writes lines of text, as `docs/plugins.md` says. `plugins/playspace-mover` is the example.

Folders in the repo:

```
shared/    common, protocol, net, video, audio, pairing
pc/        ipc, runtime, server, compositor, overlay, plugins, trackers, lighthouse, app
hmd/       quest, mock
plugins/   playspace-mover
docs/
```

`pc` and `hmd` never use each other, only `shared`.

**Rules:** one job per module. Only the four programs connect modules. Everything not needed outside a module stays private. Each module can run and be tested alone, and has a one-page README.

`yume-server` is a library with a small `main.rs`, so that `yume-app` can run the same server in a thread. `yume-app` is the only program that uses another program's code.
