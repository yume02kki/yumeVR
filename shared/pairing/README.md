# yume-pairing

Pairs an HMD with a PC by a 4-digit PIN, and seals the messages between them. Section 10 of
`docs/protocol.md` has every step and every byte.

There is no network in here. Both sides are given the messages that arrived and say what to send.

- `HmdSide` is the HMD's part: it makes the PIN to show, asks to pair, and later asks for a
  session. `PcSide` is the PC's part: it waits for the typed PIN and remembers paired HMDs.
- `Session` seals a message body and opens one. `yume-net` uses it for every message once a
  session has started.
- `read_keys` and `write_keys` keep pair keys in a file only the owner can read, under
  `~/.config/yumevr/`.

The cryptography comes from existing crates and none of it is our own: `spake2` for the PIN,
`hmac` and `sha2` for proofs and keys, `chacha20poly1305` for sealing, `getrandom` for random bytes.
