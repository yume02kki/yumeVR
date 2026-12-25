# yumeVR protocol

How the PC and the HMD talk. This is the full protocol. The MVP builds only part of it.

**In the MVP:** the header, chunks, poses with buttons, video, vibration and clock checks.
**After the MVP:** the handshake, sound, mic and PIN pairing. They're designed here so that nothing has to change when we add them.

## 1. The header

Every message starts with the same 20 bytes, in both directions, followed by the body.

| Order | Field | Size | What it's for |
|---|---|---|---|
| 1 | Version | 1 byte | Which edition of the protocol this is. Starts at 1. |
| 2 | Message counter | 4 bytes | Which message this is. |
| 3 | Message type | 1 byte | What the body contains. |
| 4 | Timestamp | 8 bytes | When the sender created the message, in nanoseconds. |
| 5 | Chunk index | 2 bytes | Which piece this is, starting at 1. |
| 6 | Total chunks | 2 bytes | How many pieces the message has. |
| 7 | Payload length | 2 bytes | Bytes of body in this packet. |

- Version always comes first. If the versions differ, refuse and show "please update".
- The counter counts messages, not packets. All chunks of one message carry the same counter. Each side keeps its own.
- Numbers are little-endian. Timestamps come from a clock that never jumps.

## 2. Chunks

A packet is at most 1,400 bytes, so it holds up to 1,380 bytes of body. Bigger messages are cut into chunks.

- A small message is chunk 1 of 1.
- Chunks can arrive in any order, and other messages can arrive between them.
- When a newer video frame starts arriving, drop an older one that's still incomplete.

## 3. Starting and stopping

**In the MVP, without the handshake:**

1. You type the PC's address in the HMD.
2. Both sides start with the same fixed settings: resolution, refresh rate, H.264 and one UDP port.
3. The HMD sends poses to the PC. The PC sends video back to the address they came from.
4. After 3 seconds without packets, the other side counts as gone. It starts again when packets return.

**After the MVP, with the handshake:**

```
HMD                                    PC
   | -- Hello: what I can do ---------> |
   | <---- Config: chosen settings ---- |
   | -- Ready ------------------------> |
   | <===== video, sound, poses =====>  |
```

- Each step has 5 seconds. After that, stop and show which step failed.
- After 3 seconds without packets, reconnect with the whole handshake.
- Either side sends Bye to leave cleanly.

**PIN pairing** comes before Hello, the first time only, and also sets up encryption. Use an existing scheme made for short codes (a PAKE, such as SPAKE2 or CPace). Until it exists, use yumeVR only on a trusted home network.

## 4. Messages

| Number | Type | Direction | Sent over | MVP |
|---|---|---|---|---|
| 1 | Hello | HMD to PC | TCP | no |
| 2 | Config | PC to HMD | TCP | no |
| 3 | Ready | HMD to PC | TCP | no |
| 4 | Bye | Both | TCP | no |
| 5 | Ping | Both | UDP | yes |
| 6 | Pong | Both | UDP | yes |
| 7 | Pose | HMD to PC | UDP | yes |
| 8 | Video frame | PC to HMD | UDP | yes |
| 9 | Vibration | PC to HMD | UDP | yes |
| 10 | Game sound | PC to HMD | UDP | no |
| 11 | Mic sound | HMD to PC | UDP | no |
| 12 | Device status | HMD to PC | UDP | no |

A **pose** is seven 4-byte decimals, 28 bytes in all: position x, y, z in metres, then rotation x, y, z, w. Directions match OpenXR: x is right, y is up and -z is forward.

## 5. MVP message bodies

**Ping:** empty. The header already says when it was sent.

**Pong**, 16 bytes

| Field | Size |
|---|---|
| When the Ping was sent, copied from its header | 8 bytes |
| When the Ping arrived | 8 bytes |

**Pose**, 128 bytes with a head and two controllers

| Field | Size |
|---|---|
| Left controller input | 20 bytes |
| Right controller input | 20 bytes |
| Number of devices | 1 byte |
| For each device: which one | 1 byte |
| For each device: its pose | 28 bytes |

- Controller input is 4 bytes of buttons, one bit each, then trigger, grip, stick x and stick y as 4-byte decimals.
- Every button's state is sent every time, so a lost packet can't lose a press.
- Buttons use these bits, the same for both controllers. Bit 0 is the lowest. The other bits are unused and always 0.

| Bit | Button |
|---|---|
| 0 | Primary: A on the right, X on the left |
| 1 | Secondary: B on the right, Y on the left |
| 2 | Menu |
| 3 | Stick click |

- Devices are 0 for the head, 1 for the left controller and 2 for the right. Trackers can use the next numbers later.
- A device that isn't tracked right now is left out of the list.

**Video frame**

| Field | Size |
|---|---|
| Head pose the frame was drawn for | 28 bytes |
| H.264 data | the rest |

It's one wide picture with both eyes side by side. The PC sends a complete picture (a keyframe) about once a second.

**Vibration**, 7 bytes

| Field | Size |
|---|---|
| Which controller | 1 byte |
| Strength, 0 to 1 | 4 bytes |
| Length in milliseconds | 2 bytes |

## 6. Bodies for after the MVP

**Hello**

| Field | Size |
|---|---|
| Width and height for each eye | 2 + 2 bytes |
| Field of view, four angles for each eye | 32 bytes |
| Distance between the eyes, in metres | 4 bytes |
| Number of refresh rates, then each one | 1 byte, then 2 each |
| Number of video formats, then each one | 1 byte, then 1 each |

**Config**, 9 bytes

| Field | Size |
|---|---|
| Width and height of the whole picture | 2 + 2 bytes |
| Refresh rate | 2 bytes |
| Video format | 1 byte |
| The PC's UDP port | 2 bytes |

**Ready**, 2 bytes: the HMD's UDP port.

**Bye**, 1 byte: the reason.

**Device status**, 3 to 67 bytes. The HMD sends it about once a second.

| Field | Size |
|---|---|
| Battery of the head, the left controller and the right controller | 1 byte each |
| The HMD's name, as UTF-8 text | the rest, at most 64 bytes |

A battery is 0 to 100 percent, or 255 when the HMD doesn't know it. A PC that never gets this message shows no battery and no name.

**Game sound** and **Mic sound:** Opus data, 10 ms in each packet, at 48 kHz. Game sound is stereo and the mic is mono. While muted, the HMD sends no mic packets at all.

## 7. When packets go wrong

| Message | Lost | Late or out of order |
|---|---|---|
| Hello, Config, Ready, Bye | TCP sends it again | can't happen |
| Ping, Pong | wait for the next one | still useful, because it carries its own times |
| Pose | use the next one | ignore it if a newer one has arrived |
| Video frame | skip it. The picture may glitch until the next keyframe | ignore it if a newer one has started |
| Vibration | that buzz is missed | play it anyway |
| Game sound, Mic sound | cover the gap with a short fade | drop it if its moment has passed |
| Device status | wait for the next one | ignore it if a newer one has arrived |

## 8. Clocks

The two clocks don't match, and they drift. Each side sends a Ping about once a second and works out the difference from the Pong. The PC uses that to predict where the head will be when a frame is seen.

## 9. Not in this version

HEVC, AV1, USB and Vive trackers.
