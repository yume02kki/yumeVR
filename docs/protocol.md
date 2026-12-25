# yumeVR protocol

How the PC and the HMD talk. This is the full protocol. The MVP builds only part of it.

**In the MVP:** the header, chunks, poses with buttons, video, vibration and clock checks.
**After the MVP:** the handshake, sound, mic and PIN pairing. They're designed here so that nothing has to change when we add them. Sound, mic, device status and PIN pairing (section 10) are built.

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
- The top bit of the message type byte (128) says the body is sealed. The other seven bits are the type. Section 10 says how sealing works.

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

**PIN pairing** comes before Hello, the first time only, and also sets up encryption. It uses SPAKE2, an existing scheme made for short codes. Section 10 has the steps. A PC that does not ask for pairing should only be used on a trusted home network.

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
| 13 | Pair start | HMD to PC | UDP | no |
| 14 | Pair answer | PC to HMD | UDP | no |
| 15 | Pair result | HMD to PC | UDP | no |
| 16 | Session start | HMD to PC | UDP | no |
| 17 | Session answer | PC to HMD | UDP | no |
| 18 | Video report | HMD to PC | UDP | no |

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
| 4 | A finger rests on the primary button |
| 5 | A finger rests on the secondary button |
| 6 | A finger rests on the stick |
| 7 | A finger rests on the trigger |
| 8 | The thumb rests on the thumb rest |

- Devices are 0 for the head, 1 for the left controller and 2 for the right. Trackers can use the next numbers later.
- A device that isn't tracked right now is left out of the list.

**Video frame**

| Field | Size |
|---|---|
| The frame's number | 4 bytes |
| Head pose the frame was drawn for | 28 bytes |
| H.264 data | the rest |

The number of a frame is one more than the number of the frame before it. A jump tells the HMD how many frames never came. A frame whose number is not above the newest one came too late and is dropped. A number 900 or more below the newest one means the PC started counting again, and the HMD follows it.

It's one wide picture with both eyes side by side. The PC sends a complete picture (a keyframe) about once a second.

Each eye's half is **squeezed**. A game draws an eye at 2560x2688, and the video has 1832x1920 for it. The lenses are sharp only around straight ahead, so the middle of the eye keeps every pixel and the edges lose some. The HMD undoes the squeeze when it draws the picture.

Across and down are squeezed the same way, each on its own. Take a place from 0 at one edge of the eye's picture to 1 at the other, and cut it in three:

| Part | Where, before squeezing | How long it is in the video |
|---|---|---|
| First edge | from 0 to `straight ahead - 0.25` | 0.6 times as long |
| Middle | the next 0.5 | 1.4 times as long |
| Second edge | the rest | 0.6 times as long |

`straight ahead` is where the eye looks straight ahead. Across it is `tan(left) / (tan(left) + tan(right))`, counted from the left edge, and down it is `tan(up) / (tan(up) + tan(down))`, counted from the top, with the angles the eye sees to each side. For a Quest 3 that is 0.621 across for the left eye, 0.379 for the right eye, and 0.403 down.

Every picture is squeezed like this, the test picture too. `yume_common::Squeeze` has the sums.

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

**Device status**, 5 to 69 bytes. The HMD sends it about once a second.

| Field | Size |
|---|---|
| Battery of the head, the left controller and the right controller | 1 byte each |
| Distance between the eyes, in tenths of a millimetre | 2 bytes |
| The HMD's name, as UTF-8 text | the rest, at most 64 bytes |

A battery is 0 to 100 percent, or 255 when the HMD doesn't know it. A PC that never gets this message shows no battery and no name.

The distance between the eyes is how far apart the HMD's lenses are set: 630 is 63 mm. It is 0 when the HMD doesn't know it. The PC draws the two eyes this far apart. It uses 63 mm until it is told, and when the distance is not between 50 and 80 mm. The lenses can be moved while the HMD is worn, so the PC follows every new value.

**Video report**, 5 bytes. The HMD sends it about five times a second, and more often while it waits for a complete picture.

| Field | Size |
|---|---|
| Video frames received since the last report | 2 bytes |
| Video frames lost since the last report | 2 bytes |
| Flags | 1 byte |

- A frame counts as lost when the numbers of the frames that came jump over it. That covers a frame of which only some chunks came and a frame of which none came.
- Bit 0 of the flags asks for a complete picture. The other bits are unused and always 0.
- The PC lowers the video's bitrate after a report with lost frames, and raises it slowly while nothing is lost.
- The PC answers a request with a complete picture, but not more often than every 150 ms. A PC that never gets this message keeps its full bitrate.

**Game sound** and **Mic sound:** Opus data, 10 ms in each packet, at 48 kHz. Game sound is stereo and the mic is mono. While muted, the HMD sends no mic packets at all.

## 7. When packets go wrong

| Message | Lost | Late or out of order |
|---|---|---|
| Hello, Config, Ready, Bye | TCP sends it again | can't happen |
| Ping, Pong | wait for the next one | still useful, because it carries its own times |
| Pose | use the next one | ignore it if a newer one has arrived |
| Video frame | skip it. The HMD keeps showing the last good picture and asks for a complete one in its Video report | ignore it if a newer one has started |
| Video report | wait for the next one | use it anyway |
| Vibration | that buzz is missed | play it anyway |
| Game sound, Mic sound | cover the gap with a short fade | drop it if its moment has passed |
| Device status | wait for the next one | ignore it if a newer one has arrived |

## 8. Clocks

The two clocks don't match, and they drift. Each side sends a Ping about once a second and works out the difference from the Pong. The PC uses that to predict where the head will be when a frame is seen.

## 9. Not in this version

HEVC, AV1, USB and Vive trackers.

## 10. PIN pairing and sealing

Pairing gives the HMD and the PC one shared secret, the **pair key**. Every time they connect they make fresh keys from it, a **session**, and seal every message with them. Sealed means encrypted, and refused if anyone changed it.

**Pairing, the first time only:**

```
HMD                                        PC
   shows a 4-digit PIN
   | -- Pair start --------------------> |
   |                                     |  you type the PIN
   | <------------------- Pair answer -- |
   | -- Pair result -------------------> |
   both now hold the pair key
```

**A session, every time they connect:**

```
HMD                                        PC
   | -- Session start -----------------> |
   | <---------------- Session answer -- |
   | <====== sealed messages ==========> |
```

These five messages are never sealed. Everything else is sealed once a session has started.

**Pair start**, 49 bytes

| Field | Size |
|---|---|
| The HMD's id, random, made once and kept | 16 bytes |
| The HMD's SPAKE2 message | 33 bytes |

**Pair answer**, 65 bytes

| Field | Size |
|---|---|
| The PC's SPAKE2 message | 33 bytes |
| The PC's proof | 32 bytes |

**Pair result**, 33 bytes

| Field | Size |
|---|---|
| 1 for paired, 0 for a wrong PIN | 1 byte |
| The HMD's proof, or zeros after a wrong PIN | 32 bytes |

**Session start**, 32 bytes

| Field | Size |
|---|---|
| The HMD's id | 16 bytes |
| 16 new random bytes from the HMD | 16 bytes |

**Session answer**, 49 bytes

| Field | Size |
|---|---|
| 1 for started, 0 when the PC doesn't know this HMD | 1 byte |
| 16 new random bytes from the PC, or zeros | 16 bytes |
| The PC's proof, or zeros | 32 bytes |

**SPAKE2** is used the way the Rust crate `spake2` 0.4 does it, with its `Ed25519Group`. The HMD is side A and the PC is side B. The password is the PIN as 4 ASCII digits. Side A's name is `yumevr hmd` and side B's is `yumevr pc`. What comes out is the 32-byte pair key.

**Proofs and keys** are all HMAC-SHA256 with the pair key as the key, over a label followed by some bytes:

| What | Label | Then |
|---|---|---|
| The PC's proof in Pair answer | `yumevr pair pc` | HMD id, HMD's SPAKE2 message, PC's SPAKE2 message |
| The HMD's proof in Pair result | `yumevr pair hmd` | the same three |
| The PC's proof in Session answer | `yumevr session pc` | HMD's random bytes, PC's random bytes |
| Key for messages to the PC | `yumevr key to pc` | HMD's random bytes, PC's random bytes |
| Key for messages to the HMD | `yumevr key to hmd` | HMD's random bytes, PC's random bytes |

**Sealing** uses ChaCha20-Poly1305. The whole body is sealed before it is cut into chunks, and comes out 16 bytes longer.

- The nonce is the message counter as 4 bytes, then 8 zero bytes.
- The type byte without the sealed bit, the counter and the timestamp are signed along with the body, 13 bytes in that order. Changing any of them makes the message fail.
- A sealed message is refused when its counter isn't higher than the last accepted one of the same type. That stops a recorded message from being played again.
- A counter must never be used twice in one session. Start a new session long before 4 billion messages. At 300 messages a second that is over 100 days.

**Rules**

- The HMD sends Pair start, or Session start once it is paired, every half second until it is answered.
- The PC sends Pair answer every half second until Pair result arrives, at most 20 times.
- Getting the same Pair answer or Session start twice gets the same reply, and is not a second try.
- A proof that doesn't match is ignored. A wrong proof in Pair answer counts as a wrong PIN.
- After every wrong PIN the HMD starts SPAKE2 again. After 3 wrong PINs it also makes a new PIN.
- The PC keeps its session while sealed messages arrive. It accepts a new Session start only after 3 seconds of silence.
- An HMD that gets "not paired" in Session answer forgets its pair key and shows a PIN again.
- A PC set to "only paired headsets" sends nothing but these five messages to an HMD without a session, and ignores every plain message from it. Otherwise it also talks to HMDs that never paired, unsealed.

**What this does not stop:** someone on the same network can send a false "wrong PIN" or "not paired", which only makes you pair again, or send packets that make the PC answer the wrong address for a moment. They can't read or change sealed messages.
