# How yumeVR fits together

A map of the codebase. Read this before picking up any other issue.

A game gives its picture to our **runtime**. The runtime passes it to the **server**, a separate program, which flattens it, compresses it and sends it over Wi-Fi. The **headset** shows it and sends back movement, buttons and mic sound. Until the Quest app exists, the **mock** stands in for the headset.

```mermaid
flowchart LR
  subgraph game["Game process"]
    G[Game] --> R[yume-runtime]
  end
  subgraph pc["Server process: yume-server"]
    C[yume-compositor] --> V[yume-video]
    N[yume-net]
    V --> N
  end
  R <-- yume-ipc --> C
  N <-- "Wi-Fi: yume-protocol" --> H["yume-mock, later yume-quest"]
```

| Module | Its one job | May use |
|---|---|---|
| `yume-common` | Types that several modules share | none |
| `yume-protocol` | Turns messages into bytes and back | common |
| `yume-net` | Sends those bytes over the network | common, protocol |
| `yume-ipc` | Links the runtime inside a game to the server | common |
| `yume-runtime` | The OpenXR library games load | common, ipc |
| `yume-compositor` | Merges the game's images into one frame | common |
| `yume-video` | Encoding and decoding | common |

Three programs connect the modules:

| Program | What it is | May use |
|---|---|---|
| `yume-server` | The PC side, including game sound and the virtual mic | every module except runtime |
| `yume-mock` | A pretend headset for testing | common, protocol, net, video |
| `yume-quest` | The real headset app | common, protocol, net |

Folders in the repo:

```
shared/    common, protocol, net, video
pc/        ipc, runtime, server, compositor
headset/   quest, mock
docs/
```

`pc` and `headset` never use each other, only `shared`.

**Rules:** one job per module. Only the three programs connect modules. Everything not needed outside a module stays private. Each module can run and be tested alone, and has a one-page README.
